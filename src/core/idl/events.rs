//! IDL event collection and version tracking.

use log::info;
use solana_pubkey::Pubkey;
use solana_rpc_client::api::response::transaction::Signature;

use super::instruction::classify_idl_instruction;
use super::types::{IdlEvent, IdlModificationType};
use crate::core::helius::Helius;
use crate::core::types::IdlVersionEntry;

/// Collects all IDL events for an Anchor program's IDL account.
///
/// Returns all events (Create, Write, SetBuffer, Other) found on the account,
/// sorted by slot descending (most recent first).
pub(super) async fn collect_anchor_idl_events(
    helius: &Helius,
    program_id: &Pubkey,
    idl_address: &Pubkey,
    min_slot: u64,
) -> eyre::Result<Vec<IdlEvent>> {
    let mut events = Vec::new();
    let mut before: Option<Signature> = None;

    loop {
        let batch = helius.fetch_txs_for_account(idl_address, &before).await?;
        if batch.is_empty() {
            break;
        }

        for tx in &batch {
            let Some(slot) = tx.slot else {
                continue;
            };
            if slot < min_slot {
                // Log summary before returning
                log_events_summary(&events);
                return Ok(events);
            }
            let Some(instrs) = &tx.instructions else {
                continue;
            };

            // Determine the type of IDL modification
            let mut mod_type: Option<IdlModificationType> = None;

            for instr in instrs {
                if let Some(t) = classify_idl_instruction(instr, program_id, idl_address) {
                    // SetBuffer takes precedence
                    if t == IdlModificationType::SetBuffer {
                        mod_type = Some(t);
                        break;
                    }
                    if mod_type.is_none() || t == IdlModificationType::Create {
                        mod_type = Some(t);
                    }
                }
                // Check inner instructions
                if let Some(inner) = &instr.inner_instructions {
                    for inner_instr in inner {
                        if let Some(t) =
                            classify_idl_instruction(inner_instr, program_id, idl_address)
                        {
                            if t == IdlModificationType::SetBuffer {
                                mod_type = Some(t);
                                break;
                            }
                            if mod_type.is_none() || t == IdlModificationType::Create {
                                mod_type = Some(t);
                            }
                        }
                    }
                }
            }

            if let Some(t) = mod_type {
                if let Some(sig) = tx.signature {
                    events.push(IdlEvent { slot, signature: sig, modification_type: t });
                }
            }
        }

        before = batch.last().and_then(|tx| tx.signature);
    }

    log_events_summary(&events);
    Ok(events)
}

/// Logs a summary of collected IDL events.
fn log_events_summary(events: &[IdlEvent]) {
    if events.is_empty() {
        return;
    }

    let creates = events.iter().filter(|e| e.modification_type == IdlModificationType::Create).count();
    let writes = events.iter().filter(|e| e.modification_type == IdlModificationType::Write).count();
    let set_buffers = events.iter().filter(|e| e.modification_type == IdlModificationType::SetBuffer).count();
    let others = events.iter().filter(|e| e.modification_type == IdlModificationType::Other).count();

    info!(
        "IDL account history: {} events total ({} Create, {} Write, {} SetBuffer, {} Other)",
        events.len(), creates, writes, set_buffers, others
    );

    // Log timeline of version-boundary events (Create and SetBuffer)
    let mut version_events: Vec<_> = events
        .iter()
        .filter(|e| {
            e.modification_type == IdlModificationType::Create
                || e.modification_type == IdlModificationType::SetBuffer
        })
        .collect();
    version_events.sort_by_key(|e| e.slot);

    if !version_events.is_empty() {
        info!("IDL version boundaries (chronological):");
        for (i, event) in version_events.iter().enumerate() {
            info!(
                "  [{}] slot {} - {}",
                i + 1,
                event.slot,
                event.modification_type
            );
        }
    }
}

/// Collects all IDL version entries for an Anchor program.
///
/// Returns a list of slots where the IDL was modified, along with the transaction
/// signature that made the modification.
///
/// Only collects SetBuffer and Create operations as "versions" since Write operations
/// are typically part of a multi-transaction sequence.
pub async fn collect_anchor_idl_versions(
    helius: &Helius,
    program_id: &Pubkey,
    idl_address: &Pubkey,
    min_slot: u64,
) -> eyre::Result<Vec<IdlVersionEntry>> {
    let events = collect_anchor_idl_events(helius, program_id, idl_address, min_slot).await?;

    // Filter to version boundaries (Create and SetBuffer)
    let versions: Vec<IdlVersionEntry> = events
        .into_iter()
        .filter(|e| {
            e.modification_type == IdlModificationType::Create
                || e.modification_type == IdlModificationType::SetBuffer
        })
        .map(|e| IdlVersionEntry { slot: e.slot, signature: e.signature })
        .collect();

    Ok(versions)
}
