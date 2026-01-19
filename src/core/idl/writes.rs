//! Write instruction handling and IDL reconstruction.

use eyre::eyre;
use solana_pubkey::Pubkey;

use super::constants::{IDL_IX_TAG_LE, IDL_VARIANT_WRITE};
use super::types::IdlWriteEntry;
use crate::core::types::{HeliusInstruction, HeliusTx};

/// Collects IDL Write data from transactions for a buffer/IDL account.
///
/// Anchor's __idl_write is an APPEND operation - each Write adds data to the end.
/// We need to collect writes in chronological order (oldest first) and concatenate.
///
/// Instruction format:
/// - 8 bytes: IDL_IX_TAG (0x40f4bc78a7e9690a in LE)
/// - 1 byte: variant (2 for Write)
/// - 4 bytes: Vec<u8> length (u32 LE)
/// - N bytes: data
pub(super) fn collect_idl_writes_from_transactions(
    txs: &[HeliusTx],
    program_id: &Pubkey,
    target_account: &Pubkey,
) -> Vec<IdlWriteEntry> {
    let mut writes = Vec::new();

    for tx in txs {
        let Some(slot) = tx.slot else {
            continue;
        };
        let Some(instrs) = &tx.instructions else {
            continue;
        };

        for instr in instrs {
            if let Some(data) = extract_idl_write_data(instr, program_id, target_account) {
                writes.push(IdlWriteEntry { slot, data });
            }
            // Also check inner instructions
            if let Some(inner) = &instr.inner_instructions {
                for inner_instr in inner {
                    if let Some(data) =
                        extract_idl_write_data(inner_instr, program_id, target_account)
                    {
                        writes.push(IdlWriteEntry { slot, data });
                    }
                }
            }
        }
    }

    // Sort by slot ascending (oldest first) - writes are appended in order
    writes.sort_by_key(|w| w.slot);
    writes
}

/// Extracts data from an IDL Write instruction.
///
/// Returns the data bytes if this is a valid Write instruction targeting the account.
fn extract_idl_write_data(
    instr: &HeliusInstruction,
    program_id: &Pubkey,
    target_account: &Pubkey,
) -> Option<Vec<u8>> {
    if instr.program_id != *program_id {
        return None;
    }

    // Write instruction has 2 accounts: [target, authority]
    let accounts = instr.accounts.as_ref()?;
    if accounts.first() != Some(target_account) {
        return None;
    }

    let raw = bs58::decode(&instr.data).into_vec().ok()?;

    // Minimum size: 8 (IDL_IX_TAG) + 1 (variant) + 4 (vec len) + 1 (at least one byte)
    if raw.len() < 14 {
        return None;
    }

    // Check IDL_IX_TAG
    if raw[..8] != IDL_IX_TAG_LE {
        return None;
    }

    // Check variant is Write (2)
    if raw[8] != IDL_VARIANT_WRITE {
        return None;
    }

    // Parse Vec<u8> length
    let data_len_bytes: [u8; 4] = raw[9..13].try_into().ok()?;
    let data_len = u32::from_le_bytes(data_len_bytes) as usize;

    // Verify we have enough data
    if raw.len() < 13 + data_len {
        return None;
    }

    Some(raw[13..13 + data_len].to_vec())
}

/// Reconstructs compressed IDL data from Write entries.
///
/// Writes are APPENDED in chronological order, so we simply concatenate.
pub(super) fn reconstruct_idl_from_writes(writes: &[IdlWriteEntry]) -> eyre::Result<Vec<u8>> {
    if writes.is_empty() {
        return Err(eyre!("No write chunks to reconstruct"));
    }

    // Concatenate all write data in order (already sorted by slot)
    let mut buffer = Vec::new();
    for entry in writes {
        buffer.extend_from_slice(&entry.data);
    }

    Ok(buffer)
}
