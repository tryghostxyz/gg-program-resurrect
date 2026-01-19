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

    // Check if the IDL account has any transactions
    let test_txs = helius.fetch_txs_for_account(&idl_address, &None).await?;
    if test_txs.is_empty() {
        info!("No Anchor IDL found for program {}", program);
        return Ok(());
    }

    info!("Found Anchor IDL account, collecting versions...");

    // Collect all versions
    let mut versions =
        collect_anchor_idl_versions(helius, program, &idl_address, min_slot).await?;

    if versions.is_empty() {
        info!("No Anchor IDL versions found at or after slot {}", min_slot);
        return Ok(());
    }

    // Sort versions by slot ascending to determine next_version_slot for each
    versions.sort_by_key(|v| v.slot);

    info!("Found {} Anchor IDL version(s)", versions.len());

    // Fetch all transactions for the IDL account
    let all_idl_txs = helius.keep_fetching_txs_for_account(&idl_address).await?;

    // Create output directory
    let anchor_dir = program_dir.join("anchor");
    tokio::fs::create_dir_all(&anchor_dir).await?;

    // Find the most recent slot
    let most_recent_slot = versions.iter().map(|v| v.slot).max().unwrap_or(0);

    // Process versions sequentially for clean logs
    for (i, version) in versions.iter().enumerate() {
        let next_version_slot = versions.get(i + 1).map(|v| v.slot);
        let is_most_recent = version.slot == most_recent_slot;

        let out_path = anchor_dir.join(format!("{}.json", version.slot));
        if tokio::fs::metadata(&out_path).await.is_ok() {
            info!("Skipping slot {} (already stored)", version.slot);
            continue;
        }

        info!(
            "Extracting IDL [{}/{}] slot {}",
            i + 1,
            versions.len(),
            version.slot
        );

        match extract_anchor_idl_from_slot(
            helius,
            program,
            &idl_address,
            version,
            &all_idl_txs,
            is_most_recent,
            next_version_slot,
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
                        warn!("Invalid JSON for slot {}: {}", version.slot, e);
                    }
                }
            }
            Ok(None) => {
                warn!("Could not extract IDL for slot {}", version.slot);
            }
            Err(e) => {
                warn!("Error extracting IDL for slot {}: {}", version.slot, e);
            }
        }
    }

    Ok(())
}
