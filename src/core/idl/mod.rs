//! Anchor IDL extraction and history collection.
//!
//! This module handles extracting historical IDL versions from Anchor programs.
//! Anchor stores IDLs in a PDA derived from the program ID.

mod address;
mod buffer;
mod constants;
mod decompression;
mod events;
mod extraction;
mod instruction;
mod types;
mod writes;

// Public re-exports
pub use address::derive_anchor_idl_address;
pub use events::collect_anchor_idl_versions;
pub use extraction::extract_anchor_idl_from_slot;
