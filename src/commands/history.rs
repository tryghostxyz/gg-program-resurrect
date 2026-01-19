use std::{path::Path, sync::Arc};

use eyre::eyre;
use log::info;
use solana_loader_v3_interface::state::UpgradeableLoaderState::Program;
use solana_pubkey::Pubkey;
use tokio::{sync::Semaphore, task::JoinSet};
use wincode::Deserialize;

use crate::core::{
    helius::Helius, reconstruct::reconstruct_from_transactions, types::UpgradeableLoaderState,
    upgrades::collect_program_change_entries,
};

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

    let mut extensions_by_position: Vec<_> = changes.extensions.clone();
    extensions_by_position.sort_by(|a, b| b.position.cmp(&a.position));
    let extensions_by_position = Arc::new(extensions_by_position);

    let semaphore = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut join_set: JoinSet<eyre::Result<()>> = JoinSet::new();

    for entry in changes.upgrades {
        let helius = helius.clone();
        let program_dir = program_dir.clone();
        let extensions_by_position = extensions_by_position.clone();
        let sem = semaphore.clone();

        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await?;

            // Use slot for filename (position format "slot:tx_index" would be awkward)
            let out_path = program_dir.join(format!("{}.so", entry.position.slot()));
            if tokio::fs::metadata(&out_path).await.is_ok() {
                info!("Skipping position {} (already stored)", entry.position);
                return Ok(());
            }

            info!("Reconstructing position {} from buffer {}", entry.position, entry.buffer);
            // prgm len >= max write buffer offset+data so we have to track total len for checksums
            // to match
            let extensions_after_this: usize = extensions_by_position
                .iter()
                .filter(|ext| ext.position > entry.position)
                .map(|ext| ext.additional_bytes as usize)
                .sum();
            let total_len = current_program_len - extensions_after_this;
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
