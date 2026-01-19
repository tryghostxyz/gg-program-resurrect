//! IDL decompression utilities.

use std::io::Read;

use eyre::eyre;
use flate2::read::ZlibDecoder;

use super::constants::ANCHOR_IDL_HEADER_SIZE;

/// Extracts and decompresses an Anchor IDL from raw account data.
///
/// Anchor IDL account layout:
/// - 8 bytes: discriminator
/// - 32 bytes: authority pubkey
/// - 4 bytes: data_len (u32 LE)
/// - N bytes: zlib-compressed IDL JSON
pub fn decompress_anchor_idl(account_data: &[u8]) -> eyre::Result<String> {
    if account_data.len() < ANCHOR_IDL_HEADER_SIZE {
        return Err(eyre!(
            "Account data too small: {} bytes (need at least {})",
            account_data.len(),
            ANCHOR_IDL_HEADER_SIZE
        ));
    }

    // Read data length
    let data_len_bytes: [u8; 4] = account_data[40..44].try_into()?;
    let data_len = u32::from_le_bytes(data_len_bytes) as usize;

    if account_data.len() < ANCHOR_IDL_HEADER_SIZE + data_len {
        return Err(eyre!(
            "Account data incomplete: {} bytes (expected {} for data)",
            account_data.len(),
            ANCHOR_IDL_HEADER_SIZE + data_len
        ));
    }

    let compressed = &account_data[ANCHOR_IDL_HEADER_SIZE..ANCHOR_IDL_HEADER_SIZE + data_len];

    // Decompress using zlib
    let mut decoder = ZlibDecoder::new(compressed);
    let mut decompressed = String::new();
    decoder.read_to_string(&mut decompressed)?;

    Ok(decompressed)
}

/// Decompresses raw zlib-compressed IDL data (without account header).
///
/// This is used when reconstructing IDL from Write instruction data,
/// which contains the raw compressed bytes without the account header.
pub fn decompress_raw_idl(compressed: &[u8]) -> eyre::Result<String> {
    if compressed.is_empty() {
        return Err(eyre!("Compressed data is empty"));
    }

    let mut decoder = ZlibDecoder::new(compressed);
    let mut decompressed = String::new();
    decoder.read_to_string(&mut decompressed)?;

    Ok(decompressed)
}
