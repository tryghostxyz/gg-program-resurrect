use crate::core::{
    helius::Helius,
    types::{
        BPF_UPGRADEABLE_LOADER, ExtendEntry, ParsedInstruction, ProgramChangeEntries, UpgradeEntry,
        UpgradeableLoaderInstruction,
    },
    SlotPosition,
};
use eyre::eyre;
use solana_pubkey::Pubkey;
use std::collections::BTreeMap;
use wincode::Deserialize;

pub async fn collect_program_change_entries(
    helius: &Helius,
    program_data_pubkey: &Pubkey,
    min_slot: u64,
) -> eyre::Result<ProgramChangeEntries> {
    let mut upgrades: BTreeMap<SlotPosition, UpgradeEntry> = BTreeMap::new();
    let mut extensions: BTreeMap<SlotPosition, ExtendEntry> = BTreeMap::new();

    // Fetch all transactions for the program data account
    let all_txs = helius.keep_fetching_txs_for_account(program_data_pubkey).await?;

    for tx in &all_txs {
        let position = tx.position();
        if position.slot() < min_slot {
            continue;
        }
        let Some(instrs) = &tx.instructions else {
            continue;
        };
        for instr in instrs {
            process_instruction(instr, position, &mut upgrades, &mut extensions)?;
        }
    }

    Ok(ProgramChangeEntries {
        upgrades: upgrades.into_values().collect(),
        extensions: extensions.into_values().collect(),
    })
}

fn process_instruction(
    instr: &ParsedInstruction,
    position: SlotPosition,
    upgrades: &mut BTreeMap<SlotPosition, UpgradeEntry>,
    extensions: &mut BTreeMap<SlotPosition, ExtendEntry>,
) -> eyre::Result<()> {
    if instr.program_id == BPF_UPGRADEABLE_LOADER {
        let raw = bs58::decode(&instr.data).into_vec()?;
        if let Ok(ix) = UpgradeableLoaderInstruction::deserialize(raw.as_slice()) {
            match ix {
                UpgradeableLoaderInstruction::Upgrade => {
                    let accounts = instr.accounts.clone().unwrap_or_default();
                    let buffer = accounts.get(2).ok_or(eyre!("missing buffer"))?;
                    upgrades.entry(position).or_insert(UpgradeEntry { position, buffer: *buffer });
                }
                UpgradeableLoaderInstruction::DeployWithMaxDataLen { .. } => {
                    let accounts = instr.accounts.clone().unwrap_or_default();
                    let buffer = accounts.get(3).ok_or(eyre!("missing buffer"))?;
                    upgrades.entry(position).or_insert(UpgradeEntry { position, buffer: *buffer });
                }
                UpgradeableLoaderInstruction::ExtendProgram { additional_bytes } => {
                    extensions.entry(position).or_insert(ExtendEntry { position, additional_bytes });
                }
                UpgradeableLoaderInstruction::ExtendProgramChecked { additional_bytes } => {
                    extensions.entry(position).or_insert(ExtendEntry { position, additional_bytes });
                }
                _ => {}
            }
        }
    }

    if let Some(inner) = &instr.inner_instructions {
        for inner_instr in inner {
            process_instruction(inner_instr, position, upgrades, extensions)?;
        }
    }

    Ok(())
}
