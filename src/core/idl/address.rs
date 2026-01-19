//! IDL account address derivation.

use solana_pubkey::Pubkey;

/// Derives the Anchor IDL address for a given program.
///
/// The derivation follows Anchor's convention:
/// 1. Find PDA with empty seeds using program as base
/// 2. Create address with seed "anchor:idl" using base and program
pub fn derive_anchor_idl_address(program_id: &Pubkey) -> Pubkey {
    let (base, _) = Pubkey::find_program_address(&[], program_id);
    Pubkey::create_with_seed(&base, "anchor:idl", program_id).expect("create_with_seed failed")
}
