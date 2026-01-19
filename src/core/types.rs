use serde::Deserialize;
use serde_with::{DisplayFromStr, serde_as};
use solana_pubkey::{Pubkey, pubkey};
use solana_rpc_client::api::response::transaction::Signature;
use wincode::{SchemaRead, containers::Pod};

pub const BPF_UPGRADEABLE_LOADER: Pubkey = pubkey!("BPFLoaderUpgradeab1e11111111111111111111111");

/// Represents a version of an IDL at a particular slot
#[derive(Debug, Clone)]
pub struct IdlVersionEntry {
    pub slot: u64,
    pub signature: Signature,
}

#[serde_as]
#[derive(Clone, Deserialize)]
pub struct HeliusTx {
    #[serde_as(as = "Option<DisplayFromStr>")]
    pub signature: Option<Signature>,
    pub slot: Option<u64>,
    pub instructions: Option<Vec<HeliusInstruction>>,
}

#[serde_as]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeliusInstruction {
    #[serde_as(as = "DisplayFromStr")]
    pub program_id: Pubkey,
    pub data: String,
    #[serde_as(as = "Option<Vec<DisplayFromStr>>")]
    pub accounts: Option<Vec<Pubkey>>,
    pub inner_instructions: Option<Vec<HeliusInstruction>>,
}

#[derive(Debug)]
pub struct WriteChunk {
    pub offset: usize,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct UpgradeEntry {
    pub slot: u64,
    pub buffer: Pubkey,
}

#[derive(Debug, Clone)]
pub struct ExtendEntry {
    pub slot: u64,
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
