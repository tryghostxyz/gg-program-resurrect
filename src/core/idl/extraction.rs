//! Main IDL extraction orchestration.

use log::{debug, info, warn};
use solana_pubkey::Pubkey;

use super::buffer::find_idl_buffer_in_transaction;
use super::decompression::{decompress_anchor_idl, decompress_raw_idl};
use super::writes::{collect_idl_writes_from_transactions, reconstruct_idl_from_writes};
use crate::core::helius::Helius;
use crate::core::types::{IdlVersionEntry, ParsedTransaction};
use crate::core::SlotPosition;

/// Tries to extract IDL content from a transaction.
///
/// This handles different scenarios:
/// 1. Direct writes to IDL account
/// 2. Set buffer operation (need to fetch buffer transactions)
/// 3. Fetching current IDL state (for most recent version)
pub async fn extract_anchor_idl_from_slot(
    helius: &Helius,
    program_id: &Pubkey,
    idl_address: &Pubkey,
    version: &IdlVersionEntry,
    all_idl_txs: &[ParsedTransaction],
    is_most_recent: bool,
    next_version_position: Option<SlotPosition>,
) -> eyre::Result<Option<String>> {
    // Find the transaction for this version
    let tx = all_idl_txs.iter().find(|tx| tx.signature == Some(version.signature));

    let Some(tx) = tx else {
        warn!("Transaction not found for signature {}", version.signature);
        return Ok(None);
    };

    // Check if this is a set_buffer operation
    if let Some(buffer) = find_idl_buffer_in_transaction(tx, program_id, idl_address) {
        info!(
            "Position {} is SetBuffer: fetching writes from buffer {}",
            version.position, buffer
        );

        // Fetch all transactions for the buffer
        let buffer_txs = helius.keep_fetching_txs_for_account(&buffer).await?;

        // Collect writes to the buffer (sorted by position, oldest first)
        let writes = collect_idl_writes_from_transactions(&buffer_txs, program_id, &buffer);

        if !writes.is_empty() {
            let first_pos = writes.first().map(|w| w.position);
            let last_pos = writes.last().map(|w| w.position);
            info!(
                "  Buffer reconstruction: {} Write txs spanning {:?}..{:?} ({} bytes total)",
                writes.len(),
                first_pos,
                last_pos,
                writes.iter().map(|w| w.data.len()).sum::<usize>()
            );

            // Reconstruct by concatenating all writes in chronological order
            let compressed_data = reconstruct_idl_from_writes(&writes)?;

            // Verify it starts with zlib header (0x78 0x9c or similar)
            if compressed_data.len() >= 2 && compressed_data[0] == 0x78 {
                match decompress_raw_idl(&compressed_data) {
                    Ok(idl) => {
                        info!(
                            "  Decompressed: {} bytes -> {} bytes JSON",
                            compressed_data.len(),
                            idl.len()
                        );
                        return Ok(Some(idl));
                    }
                    Err(e) => {
                        warn!("Decompression failed: {}", e);
                    }
                }
            } else {
                debug!(
                    "Compressed data doesn't start with zlib header: {:02x?}",
                    &compressed_data[..compressed_data.len().min(4)]
                );
            }
        }
    }

    // Try to find direct writes to the IDL account
    // For Create operations, writes happen AFTER the create position, so we filter:
    // - position >= version.position (include this version's position and after)
    // - position < next_version_position (don't include writes that belong to next version)
    let range_desc = match next_version_position {
        Some(next) => format!("{}..{}", version.position, next),
        None => format!("{}..HEAD", version.position),
    };
    info!(
        "Position {} is Create/direct: collecting writes in {}",
        version.position, range_desc
    );

    let txs_in_range: Vec<_> = all_idl_txs
        .iter()
        .filter(|t| {
            let pos = t.position();
            pos >= version.position && next_version_position.is_none_or(|next| pos < next)
        })
        .collect();

    let writes = collect_idl_writes_from_transactions(
        &txs_in_range.iter().cloned().cloned().collect::<Vec<_>>(),
        program_id,
        idl_address,
    );

    if !writes.is_empty() {
        let first_pos = writes.first().map(|w| w.position);
        let last_pos = writes.last().map(|w| w.position);
        info!(
            "  Direct reconstruction: {} Write txs spanning {:?}..{:?} ({} bytes total)",
            writes.len(),
            first_pos,
            last_pos,
            writes.iter().map(|w| w.data.len()).sum::<usize>()
        );

        let compressed_data = reconstruct_idl_from_writes(&writes)?;

        // Verify it starts with zlib header
        if compressed_data.len() >= 2 && compressed_data[0] == 0x78 {
            match decompress_raw_idl(&compressed_data) {
                Ok(idl) => {
                    info!(
                        "  Decompressed: {} bytes -> {} bytes JSON",
                        compressed_data.len(),
                        idl.len()
                    );
                    return Ok(Some(idl));
                }
                Err(e) => {
                    warn!("Decompression of direct writes failed: {}", e);
                }
            }
        }
    } else {
        info!("  No Write transactions found in range");
    }

    // If this is the most recent version, try fetching the current IDL account state
    if is_most_recent {
        info!("  Falling back to current account state (most recent version)");
        match helius.fetch_account(idl_address).await {
            Ok(account) => {
                info!("  Fetched IDL account: {} bytes", account.data.len());
                match decompress_anchor_idl(&account.data) {
                    Ok(idl) => {
                        info!(
                            "  Decompressed from account: {} bytes JSON",
                            idl.len()
                        );
                        return Ok(Some(idl));
                    }
                    Err(e) => {
                        warn!("Failed to decompress IDL from account: {}", e);
                    }
                }
            }
            Err(e) => {
                debug!("Failed to fetch IDL account: {}", e);
            }
        }
    }

    warn!("Could not extract IDL data for position {}", version.position);
    Ok(None)
}
