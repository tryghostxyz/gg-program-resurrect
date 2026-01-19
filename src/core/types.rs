use serde::Deserialize;
use serde_with::{DisplayFromStr, serde_as};
use solana_pubkey::{Pubkey, pubkey};
use solana_rpc_client::api::response::transaction::Signature;
use wincode::{SchemaRead, containers::Pod};

use super::SlotPosition;

pub const BPF_UPGRADEABLE_LOADER: Pubkey = pubkey!("BPFLoaderUpgradeab1e11111111111111111111111");

// ============================================================================
// Generic Transaction Types (provider-agnostic)
// ============================================================================

/// Represents a version of an IDL at a particular position
#[derive(Debug, Clone)]
pub struct IdlVersionEntry {
    pub position: SlotPosition,
    pub signature: Signature,
}

/// A parsed transaction with resolved account keys.
/// This is the common format used throughout the application.
#[derive(Clone, Debug)]
pub struct ParsedTransaction {
    pub signature: Option<Signature>,
    pub slot: u64,
    /// Transaction index within the slot. None if not available from the provider.
    pub transaction_index: Option<u32>,
    pub instructions: Option<Vec<ParsedInstruction>>,
}

impl ParsedTransaction {
    /// Returns the SlotPosition for this transaction.
    /// Uses transaction_index 0 if not available.
    pub fn position(&self) -> SlotPosition {
        SlotPosition::new(self.slot, self.transaction_index.unwrap_or(0))
    }
}

/// A parsed instruction with resolved pubkeys.
#[derive(Clone, Debug)]
pub struct ParsedInstruction {
    pub program_id: Pubkey,
    /// Base58-encoded instruction data
    pub data: String,
    pub accounts: Option<Vec<Pubkey>>,
    pub inner_instructions: Option<Vec<ParsedInstruction>>,
}

// ============================================================================
// Transaction Provider Trait
// ============================================================================

/// Trait for providers that can fetch transactions for accounts.
#[allow(dead_code, async_fn_in_trait)]
pub trait TransactionProvider {
    /// Fetches all transactions for an account, handling pagination internally.
    async fn fetch_transactions(&self, address: &Pubkey) -> eyre::Result<Vec<ParsedTransaction>>;
}

// ============================================================================
// Helius REST API Response Types
// ============================================================================

/// Raw transaction from Helius Enhanced Transactions API.
/// This maps directly to the JSON response.
#[serde_as]
#[derive(Clone, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HeliusTransaction {
    #[serde_as(as = "Option<DisplayFromStr>")]
    pub signature: Option<Signature>,
    pub slot: Option<u64>,
    pub instructions: Option<Vec<HeliusInstruction>>,
}

impl HeliusTransaction {
    /// Converts to the generic ParsedTransaction format.
    pub fn into_parsed(self) -> Option<ParsedTransaction> {
        Some(ParsedTransaction {
            signature: self.signature,
            slot: self.slot?,
            transaction_index: None, // REST API doesn't provide this
            instructions: self.instructions.map(|ixs| {
                ixs.into_iter().map(HeliusInstruction::into_parsed).collect()
            }),
        })
    }
}

/// Raw instruction from Helius Enhanced Transactions API.
#[serde_as]
#[derive(Clone, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HeliusInstruction {
    #[serde_as(as = "DisplayFromStr")]
    pub program_id: Pubkey,
    pub data: String,
    #[serde_as(as = "Option<Vec<DisplayFromStr>>")]
    pub accounts: Option<Vec<Pubkey>>,
    pub inner_instructions: Option<Vec<HeliusInstruction>>,
}

impl HeliusInstruction {
    /// Converts to the generic ParsedInstruction format.
    pub fn into_parsed(self) -> ParsedInstruction {
        ParsedInstruction {
            program_id: self.program_id,
            data: self.data,
            accounts: self.accounts,
            inner_instructions: self.inner_instructions.map(|ixs| {
                ixs.into_iter().map(HeliusInstruction::into_parsed).collect()
            }),
        }
    }
}

// ============================================================================
// Program Upgrade Types
// ============================================================================

#[derive(Debug)]
pub struct WriteChunk {
    pub offset: usize,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct UpgradeEntry {
    pub position: SlotPosition,
    pub buffer: Pubkey,
}

#[derive(Debug, Clone)]
pub struct ExtendEntry {
    pub position: SlotPosition,
    pub additional_bytes: u32,
}

#[derive(Debug, Clone)]
pub struct ProgramChangeEntries {
    pub upgrades: Vec<UpgradeEntry>, // initial deploy + upgrades
    pub extensions: Vec<ExtendEntry>,
}

#[derive(Debug, PartialEq, Eq, Clone, Deserialize, SchemaRead)]
pub enum UpgradeableLoaderInstruction {
    InitializeBuffer,
    Write { offset: u32, bytes: Vec<u8> },
    DeployWithMaxDataLen { max_data_len: usize },
    Upgrade,
    SetAuthority,
    Close,
    ExtendProgram { additional_bytes: u32 },
    SetAuthorityChecked,
    Migrate,
    ExtendProgramChecked { additional_bytes: u32 },
}

#[derive(SchemaRead)]
#[wincode(from = "solana_loader_v3_interface::state::UpgradeableLoaderState")]
#[allow(unused)]
pub enum UpgradeableLoaderState {
    Uninitialized,
    Buffer { authority_address: Option<Pod<Pubkey>> },
    Program { programdata_address: Pod<Pubkey> },
    ProgramData { slot: u64, upgrade_authority_address: Option<Pod<Pubkey>> },
}
