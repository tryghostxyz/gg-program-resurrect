//! Constants for Anchor IDL instruction parsing.

/// Anchor IDL account header size:
/// - 8 bytes: discriminator
/// - 32 bytes: authority pubkey
/// - 4 bytes: data_len (u32 LE)
pub const ANCHOR_IDL_HEADER_SIZE: usize = 44;

/// IDL instruction tag: sha256("anchor:idl")[..8] in little-endian.
/// This is the prefix for all Anchor IDL instructions.
pub const IDL_IX_TAG_LE: [u8; 8] = [0x40, 0xf4, 0xbc, 0x78, 0xa7, 0xe9, 0x69, 0x0a];

/// IDL instruction variants.
pub const IDL_VARIANT_CREATE: u8 = 0;
#[allow(dead_code)]
pub const IDL_VARIANT_CREATE_BUFFER: u8 = 1;
pub const IDL_VARIANT_WRITE: u8 = 2;
pub const IDL_VARIANT_SET_BUFFER: u8 = 3;
#[allow(dead_code)]
pub const IDL_VARIANT_SET_AUTHORITY: u8 = 4;
#[allow(dead_code)]
pub const IDL_VARIANT_CLOSE: u8 = 5;
#[allow(dead_code)]
pub const IDL_VARIANT_RESIZE: u8 = 6;
