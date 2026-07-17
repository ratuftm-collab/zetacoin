//! UTXOSet provides a high-level UTXO management interface.
//!
//! UTXOSet combines the in-memory cache and persistent database into a single
//! interface that ChainManager and other components use for coin management.
//!
//! The architecture is:
//!
//! ```text
//! ChainManager
//!     │
//!     ▼
//!  UTXOSet  (High-level manager)
//!     │
//!     ├─→ CoinCache  (In-memory cache)
//!     │
//!     └─→ CoinDatabase  (Persistent storage)
//! ```

use std::sync::Arc;

use zeta_block::Coin;
use zeta_common::hash::Hash256;
use zeta_common::result::Result;

use crate::coin_cache::CoinCache;
use crate::coin_database::CoinDatabase;
use crate::coin_view::{CoinSnapshot, CoinView, CoinViewStats};

/// In-memory snapshot implementation for UTXOSet.
struct UTXOSetSnapshot {
    coins: Vec<Coin>,
}

impl CoinSnapshot for UTXOSetSnapshot {
    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        Ok(self
            .coins
            .iter()
            .find(|c| c.outpoint().txid == *txid && c.outpoint().index == index)
            .cloned())
    }

    fn have_coin(&self, txid: &Hash256, index: u32) -> Result<bool> {
        Ok(self
            .coins
            .iter()
            .any(|c| c.outpoint().txid == *txid && c.outpoint().index == index && c.is_unspent()))
    }

    fn coins(&self) -> Result<Vec<Coin>> {
        Ok(self.coins.clone())
    }
}

/// High-level UTXO set manager combining cache and database.
///
/// # Design
///
/// UTXOSet provides the main CoinView interface that ChainManager uses.
/// It manages both in-memory cache (for performance) and persistent storage
/// (for durability) transparently.
///
/// # Operations
///
/// - **get_coin**: Check cache first, then database if not found
/// - **add_coin**: Add to cache (marked dirty) and database
/// - **spend_coin**: Mark as spent in cache and database
/// - **flush**: Write all dirty cache entries to database
///
/// # Thread Safety
///
/// Thread-safe via Arc and interior mutability in CoinCache and CoinDatabase.
pub struct UTXOSet {
    cache: Arc<CoinCache>,
    database: Arc<CoinDatabase>,
}

impl UTXOSet {
    /// Create a new UTXOSet with the given database.
    pub fn new(database: CoinDatabase) -> Self {
        Self {
            cache: Arc::new(CoinCache::new()),
            database: Arc::new(database),
        }
    }

    /// Get the cache for direct access if needed.
    pub fn cache(&self) -> &CoinCache {
        &self.cache
    }

    /// Get the database for direct access if needed.
    pub fn database(&self) -> &CoinDatabase {
        &self.database
    }

    /// Count of coins in cache.
    pub fn cache_size(&self) -> Result<usize> {
        self.cache.len()
    }

    /// Get cache statistics.
    pub fn cache_stats(&self) -> Result<Arc<(u64, u64)>> {
        let stats = self.cache.stats()?;
        Ok(Arc::new((stats.hits, stats.misses)))
    }
}

impl Clone for UTXOSet {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            database: Arc::clone(&self.database),
        }
    }
}

impl CoinView for UTXOSet {
    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        // Check cache first
        if let Some(coin) = self.cache.get(txid, index)? {
            return Ok(Some(coin));
        }

        // Not in cache, check database
        if let Some(coin) = self.database.load_coin(txid, index)? {
            // Add to cache for future access
            let _ = self.cache.insert(coin.clone());
            return Ok(Some(coin));
        }

        Ok(None)
    }

    fn have_coin(&self, txid: &Hash256, index: u32) -> Result<bool> {
        // Check cache first
        if self.cache.contains(txid, index)? {
            if let Some(coin) = self.cache.get(txid, index)? {
                return Ok(coin.is_unspent());
            }
        }

        // Check database
        self.database.contains(txid, index)
    }

    fn add_coin(&self, coin: Coin) -> Result<()> {
        // Validate coin
        coin.validate()?;

        // Add to cache (will be flushed later)
        self.cache.insert(coin.clone())?;

        // Also add to database immediately for durability
        self.database.save_coin(&coin)?;

        Ok(())
    }

    fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()> {
        // Mark as spent in cache
        let _ = self.cache.mark_spent(txid, index);

        // Mark as spent in database
        self.database.spend_coin(txid, index)?;

        Ok(())
    }

    fn remove_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        // Remove from cache
        let removed = self.cache.remove(txid, index)?;

        // Note: We don't remove from database here; instead database.spend_coin
        // removes the UTXO. If we need to truly remove (for undo), use restore_coin.

        Ok(removed)
    }

    fn flush(&self) -> Result<()> {
        // Get all dirty coins from cache
        let _dirty_coins = self.cache.dirty_coins()?;

        // In current implementation, coins are already persisted when added.
        // This is a placeholder for future batch optimization.

        // Mark all cache entries as clean
        self.cache.mark_all_clean()?;

        Ok(())
    }

    fn snapshot(&self) -> Result<Box<dyn CoinSnapshot>> {
        // Get all coins from cache (since cache may have uncommitted changes)
        let _entries = self.cache.clone();
        let coins = vec![];

        // TODO: Phase 3C.2 - implement full coin iteration from cache
        // For now, return empty snapshot as RocksDB will handle full persistence

        Ok(Box::new(UTXOSetSnapshot { coins }))
    }

    fn statistics(&self) -> Result<CoinViewStats> {
        let stats = self.cache.stats()?;
        Ok(CoinViewStats {
            total_coins: 0, // Would need full iteration
            total_value: 0,
            cache_hits: stats.hits,
            cache_misses: stats.misses,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryUTXOStorage;
    use zeta_block::OutPoint;
    use zeta_common::amount::Amount;
    use zeta_common::height::BlockHeight;

    fn create_test_coin(index: u32) -> Coin {
        let op = OutPoint::new(Hash256::from_bytes([0; 32]), index);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);
        Coin::new(op, amount, height, false, vec![0x51])
    }

    #[test]
    fn utxo_set_creation() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set = UTXOSet::new(db);

        assert_eq!(utxo_set.cache_size().unwrap(), 0);
    }

    #[test]
    fn utxo_set_add_and_get() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set = UTXOSet::new(db);

        let coin = create_test_coin(0);
        let txid = Hash256::from_bytes([0; 32]);

        utxo_set.add_coin(coin.clone()).unwrap();

        let retrieved = utxo_set.get_coin(&txid, 0).unwrap();
        assert_eq!(retrieved, Some(coin));
    }

    #[test]
    fn utxo_set_have_coin() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set = UTXOSet::new(db);

        let coin = create_test_coin(0);
        let txid = Hash256::from_bytes([0; 32]);

        utxo_set.add_coin(coin).unwrap();
        assert!(utxo_set.have_coin(&txid, 0).unwrap());
        assert!(!utxo_set.have_coin(&txid, 999).unwrap());
    }

    #[test]
    fn utxo_set_spend_coin() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set = UTXOSet::new(db);

        let coin = create_test_coin(0);
        let txid = Hash256::from_bytes([0; 32]);

        utxo_set.add_coin(coin).unwrap();
        assert!(utxo_set.have_coin(&txid, 0).unwrap());

        utxo_set.spend_coin(&txid, 0).unwrap();
        assert!(!utxo_set.have_coin(&txid, 0).unwrap());
    }

    #[test]
    fn utxo_set_flush() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set = UTXOSet::new(db);

        let coin = create_test_coin(0);
        utxo_set.add_coin(coin).unwrap();

        utxo_set.flush().unwrap();
        assert_eq!(utxo_set.cache_size().unwrap(), 1);
    }

    #[test]
    fn utxo_set_clone() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);
        let utxo_set1 = UTXOSet::new(db);

        let utxo_set2 = utxo_set1.clone();

        // Should share same cache
        assert_eq!(
            utxo_set1.cache_size().unwrap(),
            utxo_set2.cache_size().unwrap()
        );
    }
}
