use std::path::Path;
use std::sync::Arc;

use eyre::eyre;
use log::info;
use solana_loader_v3_interface::state::UpgradeableLoaderState::Program;
use solana_pubkey::Pubkey;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use wincode::Deserialize;

use crate::core::helius::Helius;
use crate::core::reconstruct::reconstruct_from_transactions;
use crate::core::types::UpgradeableLoaderState;
use crate::core::upgrades::collect_program_change_entries;

pub async fn reconstruct_older_versions(
    program: &Pubkey,
    min_slot: u64,
    output_dir: &Path,
    concurrency: usize,
    max_rps: u32,
) -> eyre::Result<()> {
    dotenvy::dotenv().ok();

    let helius = Arc::new(Helius::new(max_rps)?);

    let program_account = helius.fetch_account(program).await?;
    let program_state = UpgradeableLoaderState::deserialize(&program_account.data)?;
    let programdata_address = match program_state {
        Program { programdata_address } => programdata_address,
        _ => return Err(eyre!("account is not an upgradeable Program")),
    };

    let programdata_account = helius.fetch_account(&programdata_address).await?;
    const PROGRAMDATA_HEADER_SIZE: usize = 45;
    let current_program_len = programdata_account.data.len() - PROGRAMDATA_HEADER_SIZE;

    info!("Collecting upgrades for ProgramData {programdata_address} (slot >= {min_slot})");
    let changes = collect_program_change_entries(&helius, &programdata_address, min_slot).await?;

    let program_dir = output_dir.join(program.to_string());
    tokio::fs::create_dir_all(&program_dir).await?;

    if changes.upgrades.is_empty() {
        info!("No upgrades found at or after slot {min_slot}");
        return Ok(());
    }

    let mut extensions_by_slot: Vec<_> = changes.extensions.clone();
    extensions_by_slot.sort_by(|a, b| b.slot.cmp(&a.slot));
    let extensions_by_slot = Arc::new(extensions_by_slot);

    let semaphore = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut join_set: JoinSet<eyre::Result<()>> = JoinSet::new();

    for entry in changes.upgrades {
        let helius = helius.clone();
        let program_dir = program_dir.clone();
        let extensions_by_slot = extensions_by_slot.clone();
        let sem = semaphore.clone();

        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await?;

            let out_path = program_dir.join(format!("{}.so", entry.slot));
            if tokio::fs::metadata(&out_path).await.is_ok() {
                info!("Skipping slot {} (already stored)", entry.slot);
                return Ok(());
            }

            info!("Reconstructing slot {} from buffer {}", entry.slot, entry.buffer);
            // prgm len >= max write buffer offset+data so we have to track total len for checksums to match
            let extensions_after_this_slot: usize = extensions_by_slot
                .iter()
                .filter(|ext| ext.slot > entry.slot)
                .map(|ext| ext.additional_bytes as usize)
                .sum();
            let total_len = current_program_len - extensions_after_this_slot;
            let buffer_txs = helius.keep_fetching_txs_for_account(&entry.buffer).await?;
            let reconstructed =
                reconstruct_from_transactions(&entry.buffer, &buffer_txs, total_len)?;
            tokio::fs::write(&out_path, &reconstructed).await?;
            info!("Wrote {} from {} buffer txs", out_path.display(), buffer_txs.len());

            Ok(())
        });
    }

    while let Some(res) = join_set.join_next().await {
        res??;
    }

    Ok(())
}
