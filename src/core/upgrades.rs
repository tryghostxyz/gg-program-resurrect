use crate::core::{
    helius::Helius,
    types::{
        BPF_UPGRADEABLE_LOADER, ExtendEntry, HeliusInstruction, ProgramChangeEntries, UpgradeEntry,
        UpgradeableLoaderInstruction,
    },
};
use eyre::eyre;
use solana_pubkey::Pubkey;
use solana_rpc_client::api::response::transaction::Signature;
use std::collections::BTreeMap;
use wincode::Deserialize;

pub async fn collect_program_change_entries(
    helius: &Helius,
    program_data_pubkey: &Pubkey,
    min_slot: u64,
) -> eyre::Result<ProgramChangeEntries> {
    let mut before: Option<Signature> = None;
    let mut upgrades: BTreeMap<u64, UpgradeEntry> = BTreeMap::new();
    let mut extensions: BTreeMap<u64, ExtendEntry> = BTreeMap::new();

    loop {
        let batch = helius.fetch_txs_for_account(program_data_pubkey, &before).await?;
        if batch.is_empty() {
            break;
        }

        for tx in &batch {
            let Some(slot) = tx.slot else {
                continue;
            };
            if slot < min_slot {
                return Ok(ProgramChangeEntries {
                    upgrades: upgrades.into_values().collect(),
                    extensions: extensions.into_values().collect(),
                });
            }
            let Some(instrs) = &tx.instructions else {
                continue;
            };
            for instr in instrs {
                process_instruction(instr, slot, &mut upgrades, &mut extensions)?;
            }
        }

        before = batch.last().and_then(|tx| tx.signature);
    }

    Ok(ProgramChangeEntries {
        upgrades: upgrades.into_values().collect(),
        extensions: extensions.into_values().collect(),
    })
}

fn process_instruction(
    instr: &HeliusInstruction,
    slot: u64,
    upgrades: &mut BTreeMap<u64, UpgradeEntry>,
    extensions: &mut BTreeMap<u64, ExtendEntry>,
) -> eyre::Result<()> {
    if instr.program_id == BPF_UPGRADEABLE_LOADER {
        let raw = bs58::decode(&instr.data).into_vec()?;
        if let Ok(ix) = UpgradeableLoaderInstruction::deserialize(raw.as_slice()) {
            match ix {
                UpgradeableLoaderInstruction::Upgrade => {
                    let accounts = instr.accounts.clone().unwrap_or_default();
                    let buffer = accounts.get(2).ok_or(eyre!("missing buffer"))?;
                    upgrades.entry(slot).or_insert(UpgradeEntry { slot, buffer: *buffer });
                }
                UpgradeableLoaderInstruction::DeployWithMaxDataLen { .. } => {
                    let accounts = instr.accounts.clone().unwrap_or_default();
                    let buffer = accounts.get(3).ok_or(eyre!("missing buffer"))?;
                    upgrades.entry(slot).or_insert(UpgradeEntry { slot, buffer: *buffer });
                }
                UpgradeableLoaderInstruction::ExtendProgram { additional_bytes } => {
                    extensions.entry(slot).or_insert(ExtendEntry { slot, additional_bytes });
                }
                UpgradeableLoaderInstruction::ExtendProgramChecked { additional_bytes } => {
                    extensions.entry(slot).or_insert(ExtendEntry { slot, additional_bytes });
                }
                _ => {}
            }
        }
    }

    if let Some(inner) = &instr.inner_instructions {
        for inner_instr in inner {
            process_instruction(inner_instr, slot, upgrades, extensions)?;
        }
    }

    Ok(())
}
