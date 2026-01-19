//! Buffer extraction from SetBuffer operations.

use solana_pubkey::Pubkey;

use super::constants::IDL_VARIANT_SET_BUFFER;
use super::instruction::parse_idl_instruction_variant;
use crate::core::types::{ParsedInstruction, ParsedTransaction};

/// Extracts the buffer account from an `__idl_set_buffer` instruction.
///
/// For set_buffer, the account layout is: [buffer, idl_account, authority]
fn extract_buffer_from_set_buffer(
    instr: &ParsedInstruction,
    program_id: &Pubkey,
    idl_address: &Pubkey,
) -> Option<Pubkey> {
    if instr.program_id != *program_id {
        return None;
    }

    // Verify this is actually a SetBuffer instruction
    let variant = parse_idl_instruction_variant(instr)?;
    if variant != IDL_VARIANT_SET_BUFFER {
        return None;
    }

    let accounts = instr.accounts.as_ref()?;

    // Check if IDL account is second account (index 1)
    if accounts.get(1) != Some(idl_address) {
        return None;
    }

    // Buffer is first account (index 0)
    accounts.first().copied()
}

/// Attempts to find the buffer used in an IDL-modifying transaction.
pub(super) fn find_idl_buffer_in_transaction(
    tx: &ParsedTransaction,
    program_id: &Pubkey,
    idl_address: &Pubkey,
) -> Option<Pubkey> {
    let instrs = tx.instructions.as_ref()?;

    for instr in instrs {
        if let Some(buffer) = extract_buffer_from_set_buffer(instr, program_id, idl_address) {
            return Some(buffer);
        }
        if let Some(inner) = &instr.inner_instructions {
            for inner_instr in inner {
                if let Some(buffer) =
                    extract_buffer_from_set_buffer(inner_instr, program_id, idl_address)
                {
                    return Some(buffer);
                }
            }
        }
    }

    None
}
