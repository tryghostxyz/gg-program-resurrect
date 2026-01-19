//! Type definitions for IDL operations.

use solana_rpc_client::api::response::transaction::Signature;

use crate::core::SlotPosition;

/// Identifies the type of IDL modification in a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdlModificationType {
    /// SetBuffer: atomically replaces IDL content from a buffer
    SetBuffer,
    /// Write: appends data (may be part of a sequence)
    Write,
    /// Create: creates the IDL account
    Create,
    /// Other IDL instruction (SetAuthority, Close, Resize)
    Other,
}

impl std::fmt::Display for IdlModificationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdlModificationType::SetBuffer => write!(f, "SetBuffer"),
            IdlModificationType::Write => write!(f, "Write"),
            IdlModificationType::Create => write!(f, "Create"),
            IdlModificationType::Other => write!(f, "Other"),
        }
    }
}

/// An IDL event detected on the IDL account.
#[derive(Debug, Clone)]
pub struct IdlEvent {
    pub position: SlotPosition,
    pub signature: Signature,
    pub modification_type: IdlModificationType,
}

/// Represents a Write instruction with its position for ordering.
#[derive(Debug, Clone)]
pub(crate) struct IdlWriteEntry {
    pub position: SlotPosition,
    pub data: Vec<u8>,
}
