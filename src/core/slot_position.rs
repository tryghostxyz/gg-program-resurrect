/// Represents a chronological position in the Solana ledger.
///
/// Provides definitive ordering of transactions: first by slot, then by
/// transaction index within the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotPosition {
    pub slot: u64,
    pub tx_index: u32,
}

impl SlotPosition {
    pub fn new(slot: u64, tx_index: u32) -> Self {
        Self { slot, tx_index }
    }

    pub fn slot(&self) -> u64 {
        self.slot
    }
}

impl std::fmt::Display for SlotPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.slot, self.tx_index)
    }
}
