use std::collections::HashSet;

use zeta_block::Transaction;
use zeta_common::types::TransactionId;

/// Reference to a specific transaction input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputReference {
    /// Transaction id of the referenced output.
    pub txid: TransactionId,
    /// Output index of the referenced output.
    pub index: u32,
}

/// Entry stored in the mempool for an accepted transaction.
#[derive(Clone, Debug)]
pub struct TransactionEntry {
    /// Transaction identifier.
    pub txid: TransactionId,
    /// Transaction payload.
    pub transaction: Transaction,
    /// Total fee paid by the transaction.
    pub fee: u64,
    /// Fee rate in satoshis per thousand bytes.
    pub fee_rate: u128,
    /// Estimated transaction size in bytes.
    pub size: usize,
    /// Estimated transaction weight in units.
    pub weight: usize,
    /// When the transaction was received.
    pub received_at: u64,
    /// Optional expiry timestamp.
    pub expires_at: Option<u64>,
    /// Direct parents in the mempool.
    pub parents: HashSet<TransactionId>,
    /// Direct children in the mempool.
    pub children: HashSet<TransactionId>,
}

/// Orphan transaction metadata.
#[derive(Clone, Debug)]
pub struct OrphanEntry {
    /// Transaction identifier.
    pub txid: TransactionId,
    /// Orphan transaction.
    pub transaction: Transaction,
    /// Set of missing inputs preventing admission.
    pub missing_inputs: HashSet<InputReference>,
    /// Estimated fee of the orphan transaction when inputs become available.
    pub fee: u64,
    /// Transaction size in bytes.
    pub size: usize,
    /// When the orphan was received.
    pub received_at: u64,
    /// When the orphan expires.
    pub expires_at: u64,
}

impl TransactionEntry {
    /// Return true if this transaction has children in the mempool.
    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }
}
