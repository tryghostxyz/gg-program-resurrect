//! IDL History command implementation
//!
//! Fetches and stores historical IDL versions for Solana programs using
//! Anchor-style IDL format.

use std::path::Path;
use std::sync::Arc;

use log::{info, warn};
use solana_pubkey::Pubkey;

use crate::core::{
    helius::Helius,
    idl::{collect_anchor_idl_versions, derive_anchor_idl_address, extract_anchor_idl_from_slot},
};

/// Fetches and stores historical IDL versions for a program using Anchor format.
pub async fn fetch_idl_history(
    program: &Pubkey,
    min_slot: u64,
    output_dir: &Path,
    max_rps: u32,
) -> eyre::Result<()> {
    dotenvy::dotenv().ok();

    let helius = Arc::new(Helius::new(max_rps)?);

    let program_dir = output_dir.join(program.to_string());

    process_anchor_idl(&helius, program, min_slot, &program_dir).await
}

/// Processes Anchor-style IDL history.
async fn process_anchor_idl(
    helius: &Arc<Helius>,
    program: &Pubkey,
    min_slot: u64,
    program_dir: &Path,
) -> eyre::Result<()> {
    let idl_address = derive_anchor_idl_address(program);
    info!("Checking Anchor IDL at {}", idl_address);
    info!("Collecting Anchor IDL versions...");

    // Collect all versions
    let mut versions =
        collect_anchor_idl_versions(helius, program, &idl_address, min_slot).await?;

    if versions.is_empty() {
        info!("No Anchor IDL versions found at or after slot {}", min_slot);
        return Ok(());
    }

    // Sort versions by position ascending to determine next_version_slot for each
    versions.sort_by_key(|v| v.position);

    info!("Found {} Anchor IDL version(s)", versions.len());

    // Fetch all transactions for the IDL account
    let all_idl_txs = helius.keep_fetching_txs_for_account(&idl_address).await?;

    // Create output directory
    let anchor_dir = program_dir.join("anchor");
    tokio::fs::create_dir_all(&anchor_dir).await?;

    // Find the most recent position
    let most_recent_position = versions.iter().map(|v| v.position).max();

    // Process versions sequentially for clean logs
    for (i, version) in versions.iter().enumerate() {
        let next_version_position = versions.get(i + 1).map(|v| v.position);
        let is_most_recent = Some(version.position) == most_recent_position;

        // Use slot for filename (position format "slot:tx_index" would be awkward)
        let out_path = anchor_dir.join(format!("{}.json", version.position.slot()));
        if tokio::fs::metadata(&out_path).await.is_ok() {
            info!("Skipping position {} (already stored)", version.position);
            continue;
        }

        info!(
            "Extracting IDL [{}/{}] position {}",
            i + 1,
            versions.len(),
            version.position
        );

        match extract_anchor_idl_from_slot(
            helius,
            program,
            &idl_address,
            version,
            &all_idl_txs,
            is_most_recent,
            next_version_position,
        )
        .await
        {
            Ok(Some(idl)) => {
                // Validate it's valid JSON and format it
                match serde_json::from_str::<serde_json::Value>(&idl) {
                    Ok(json) => {
                        let formatted = serde_json::to_string_pretty(&json)?;
                        tokio::fs::write(&out_path, &formatted).await?;
                        info!("Wrote {}", out_path.display());
                    }
                    Err(e) => {
                        warn!("Invalid JSON for position {}: {}", version.position, e);
                    }
                }
            }
            Ok(None) => {
                warn!("Could not extract IDL for position {}", version.position);
            }
            Err(e) => {
                warn!("Error extracting IDL for position {}: {}", version.position, e);
            }
        }
    }

    Ok(())
}
