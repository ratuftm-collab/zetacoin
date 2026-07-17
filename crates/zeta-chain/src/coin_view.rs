//! CoinView provides a unified abstraction for accessing and modifying coins.
//!
//! This trait is the primary interface that ChainManager and other high-level
//! components use to interact with UTXOs. It abstracts away the complexity of
//! caching, persistence, and concurrent access.

use zeta_block::Coin;
use zeta_common::hash::Hash256;
use zeta_common::result::Result;

/// Trait representing a view of all coins with get/add/spend operations.
///
/// # Abstraction
///
/// CoinView is completely independent of the underlying backend (memory, RocksDB, etc).
/// It provides a consistent interface for:
/// - Retrieving coins
/// - Adding new coins (from transactions)
/// - Spending coins (marking as spent)
/// - Flushing changes to storage
/// - Snapshots for consistent reads
///
/// # Thread Safety
///
/// All implementations must be Send + Sync, supporting concurrent readers
/// and single writer at a time.
///
/// # No Business Logic
///
/// CoinView contains NO:
/// - Consensus rules
/// - Validation logic
/// - Script execution
/// - Signature verification
/// - Mining logic
///
/// It is a pure data abstraction layer.
pub trait CoinView: Send + Sync {
    /// Get a coin by transaction hash and output index.
    ///
    /// Returns Ok(Some(coin)) if found, Ok(None) if not found.
    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>>;

    /// Check if a coin exists and is unspent.
    fn have_coin(&self, txid: &Hash256, index: u32) -> Result<bool>;

    /// Add a coin (new UTXO created).
    ///
    /// Returns error if coin already exists.
    fn add_coin(&self, coin: Coin) -> Result<()>;

    /// Spend a coin (mark as spent).
    ///
    /// Returns error if coin doesn't exist or is already spent.
    fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()>;

    /// Remove a coin from the view (typically for undo).
    ///
    /// Returns the removed coin, or None if not found.
    fn remove_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>>;

    /// Flush all pending changes to underlying storage.
    fn flush(&self) -> Result<()>;

    /// Create a snapshot for consistent multi-operation reads.
    ///
    /// The snapshot should capture the current state and prevent modifications
    /// during iteration or multiple related operations.
    fn snapshot(&self) -> Result<Box<dyn CoinSnapshot>>;

    /// Get statistics about the coin set.
    fn statistics(&self) -> Result<CoinViewStats> {
        Ok(CoinViewStats::default())
    }
}

/// A consistent snapshot of the coin state at a point in time.
///
/// Snapshots prevent races where reads are interleaved with writes.
pub trait CoinSnapshot: Send + Sync {
    /// Get a coin from the snapshot.
    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>>;

    /// Check if a coin exists in the snapshot.
    fn have_coin(&self, txid: &Hash256, index: u32) -> Result<bool>;

    /// Iterate over all coins in the snapshot.
    fn coins(&self) -> Result<Vec<Coin>>;
}

/// Statistics about coin state (for monitoring and debugging).
#[derive(Debug, Clone, Default)]
pub struct CoinViewStats {
    /// Total number of unspent coins
    pub total_coins: u64,
    /// Total value of all unspent coins
    pub total_value: u128,
    /// Number of cache hits (if applicable)
    pub cache_hits: u64,
    /// Number of cache misses (if applicable)
    pub cache_misses: u64,
}
