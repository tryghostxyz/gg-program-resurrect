//! IDL instruction parsing and classification.

use solana_pubkey::Pubkey;

use super::constants::{
    IDL_IX_TAG_LE, IDL_VARIANT_CREATE, IDL_VARIANT_SET_BUFFER, IDL_VARIANT_WRITE,
};
use super::types::IdlModificationType;
use crate::core::types::HeliusInstruction;

/// Classifies an IDL instruction by its type.
pub(super) fn classify_idl_instruction(
    instr: &HeliusInstruction,
    program_id: &Pubkey,
    idl_address: &Pubkey,
) -> Option<IdlModificationType> {
    if instr.program_id != *program_id {
        return None;
    }

    // Check if IDL account is in the instruction's accounts
    let accounts = instr.accounts.as_ref()?;
    if !accounts.contains(idl_address) {
        return None;
    }

    // Parse the instruction variant
    let variant = parse_idl_instruction_variant(instr)?;

    Some(match variant {
        IDL_VARIANT_CREATE => IdlModificationType::Create,
        IDL_VARIANT_WRITE => IdlModificationType::Write,
        IDL_VARIANT_SET_BUFFER => IdlModificationType::SetBuffer,
        _ => IdlModificationType::Other,
    })
}

/// Parses an IDL instruction and returns the variant if valid.
pub(super) fn parse_idl_instruction_variant(instr: &HeliusInstruction) -> Option<u8> {
    let raw = bs58::decode(&instr.data).into_vec().ok()?;
    if raw.len() < 9 {
        return None;
    }
    if raw[..8] != IDL_IX_TAG_LE {
        return None;
    }
    Some(raw[8])
}
