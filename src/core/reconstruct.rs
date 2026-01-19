use crate::core::types::{
    BPF_UPGRADEABLE_LOADER, ParsedTransaction, UpgradeableLoaderInstruction, WriteChunk,
};
use eyre::eyre;
use solana_pubkey::Pubkey;

pub fn reconstruct_from_transactions(
    target: &Pubkey,
    items: &[ParsedTransaction],
    total_len: usize,
) -> eyre::Result<Vec<u8>> {
    let mut chunks = Vec::new();
    for item in items {
        for instr in item.instructions.clone().unwrap_or_default() {
            if instr.program_id != BPF_UPGRADEABLE_LOADER {
                continue;
            }

            if let Some(chunk) = decode_write(&instr.data)? {
                let is_valid_target = instr
                    .accounts
                    .as_ref()
                    .and_then(|accounts| accounts.first())
                    .map(|account| account == target)
                    .unwrap_or(false);

                if is_valid_target {
                    chunks.push(chunk);
                }
            }
        }
    }

    if chunks.is_empty() {
        return Err(eyre!("no BPF upgradeable Write instructions found"));
    }

    let mut buffer = vec![0u8; total_len];

    for chunk in chunks {
        let end = chunk.offset + chunk.data.len();
        if end > buffer.len() {
            return Err(eyre!(
                "write chunk out of bounds at offset {} (len {})",
                chunk.offset,
                chunk.data.len()
            ));
        }
        buffer[chunk.offset..end].copy_from_slice(&chunk.data);
    }

    Ok(buffer)
}

fn decode_write(data_b58: &str) -> eyre::Result<Option<WriteChunk>> {
    let raw = bs58::decode(data_b58).into_vec()?;

    let instruction: UpgradeableLoaderInstruction = wincode::deserialize(&raw)?;
    let UpgradeableLoaderInstruction::Write { offset, bytes } = instruction else {
        return Ok(None);
    };

    Ok(Some(WriteChunk { offset: offset as usize, data: bytes }))
}
