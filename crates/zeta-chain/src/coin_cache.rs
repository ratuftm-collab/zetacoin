//! CoinCache provides an in-memory cache layer for coin access.
//!
//! The cache sits between ChainManager and permanent storage, reducing
//! the number of storage lookups through:
//! - Frequently accessed coins (hot data)
//! - Recent coins from newly connected blocks
//! - Tracking dirty entries for batch writes

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use zeta_block::Coin;
use zeta_common::hash::Hash256;
use zeta_common::result::Result;
use zeta_common::ZetaError;

/// In-memory cache entry status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CacheEntryStatus {
    /// Fresh from storage
    Clean,
    /// Modified but not yet flushed
    Dirty,
    /// Marked for deletion
    #[allow(dead_code)]
    Deleted,
}

/// A single cache entry.
#[derive(Debug, Clone)]
struct CacheEntry {
    coin: Option<Coin>,
    status: CacheEntryStatus,
}

/// In-memory cache for coins.
///
/// # Design
///
/// The cache maintains:
/// - A HashMap of coins indexed by (txid, index)
/// - Status tracking (clean/dirty/deleted)
/// - Statistics (hits, misses)
/// - Thread-safe access via Arc<RwLock<>>
///
/// # Usage
///
/// The cache is NOT a full CoinView; it's a component that feeds data
/// to a full CoinView implementation. Typically used with CoinDatabase
/// to create a complete view.
///
/// # Thread Safety
///
/// Uses RwLock to allow concurrent readers. Writers take exclusive locks.
pub struct CoinCache {
    entries: Arc<RwLock<HashMap<(Hash256, u32), CacheEntry>>>,
    stats: Arc<RwLock<CoinCacheStats>>,
}

/// Statistics for cache performance monitoring.
#[derive(Debug, Clone, Default)]
pub struct CoinCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub inserts: u64,
    pub updates: u64,
    pub deletes: u64,
}

impl CoinCache {
    /// Create a new empty cache.
    pub fn new() -> Self {
        Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            stats: Arc::new(RwLock::new(CoinCacheStats::default())),
        }
    }

    /// Try to get a coin from cache.
    ///
    /// Returns Ok(Some(coin)) if found, Ok(None) if not found.
    /// Automatically updates hit/miss statistics.
    pub fn get(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        let entries = self
            .entries
            .read()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        if let Some(entry) = entries.get(&(*txid, index)) {
            let mut stats = self
                .stats
                .write()
                .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;
            stats.hits += 1;

            Ok(entry.coin.clone())
        } else {
            let mut stats = self
                .stats
                .write()
                .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;
            stats.misses += 1;

            Ok(None)
        }
    }

    /// Check if a coin exists in cache (without updating stats).
    pub fn contains(&self, txid: &Hash256, index: u32) -> Result<bool> {
        let entries = self
            .entries
            .read()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        Ok(entries.contains_key(&(*txid, index)))
    }

    /// Insert a coin into cache (marks as dirty).
    pub fn insert(&self, coin: Coin) -> Result<()> {
        let mut entries = self
            .entries
            .write()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        let key = (*coin.outpoint().txid(), coin.outpoint().index);

        if entries.contains_key(&key) {
            return Err(ZetaError::ValidationError("coin already in cache".into()));
        }

        entries.insert(
            key,
            CacheEntry {
                coin: Some(coin),
                status: CacheEntryStatus::Dirty,
            },
        );

        let mut stats = self
            .stats
            .write()
            .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;
        stats.inserts += 1;

        Ok(())
    }

    /// Mark a coin as spent (marks as dirty).
    pub fn mark_spent(&self, txid: &Hash256, index: u32) -> Result<()> {
        let mut entries = self
            .entries
            .write()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        let key = (*txid, index);
        if let Some(entry) = entries.get_mut(&key) {
            if let Some(coin) = &mut entry.coin {
                coin.mark_spent();
                entry.status = CacheEntryStatus::Dirty;

                let mut stats = self
                    .stats
                    .write()
                    .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;
                stats.updates += 1;

                return Ok(());
            }
        }

        Err(ZetaError::StorageError("coin not found in cache".into()))
    }

    /// Remove a coin from cache (marks as deleted).
    pub fn remove(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        let mut entries = self
            .entries
            .write()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        let key = (*txid, index);
        if let Some(entry) = entries.remove(&key) {
            let mut stats = self
                .stats
                .write()
                .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;
            stats.deletes += 1;

            Ok(entry.coin)
        } else {
            Ok(None)
        }
    }

    /// Get all coins with dirty status (need to be flushed).
    pub fn dirty_coins(&self) -> Result<Vec<Coin>> {
        let entries = self
            .entries
            .read()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        let coins = entries
            .values()
            .filter(|e| e.status == CacheEntryStatus::Dirty)
            .filter_map(|e| e.coin.clone())
            .collect();

        Ok(coins)
    }

    /// Mark all entries as clean (after successful flush).
    pub fn mark_all_clean(&self) -> Result<()> {
        let mut entries = self
            .entries
            .write()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        for entry in entries.values_mut() {
            entry.status = CacheEntryStatus::Clean;
        }

        Ok(())
    }

    /// Clear all entries.
    pub fn clear(&self) -> Result<()> {
        let mut entries = self
            .entries
            .write()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        entries.clear();

        Ok(())
    }

    /// Get current cache statistics.
    pub fn stats(&self) -> Result<CoinCacheStats> {
        let stats = self
            .stats
            .read()
            .map_err(|e| ZetaError::StorageError(format!("stats lock poisoned: {}", e)))?;

        Ok(stats.clone())
    }

    /// Get the number of entries in cache.
    pub fn len(&self) -> Result<usize> {
        let entries = self
            .entries
            .read()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        Ok(entries.len())
    }

    /// Check if cache is empty.
    pub fn is_empty(&self) -> Result<bool> {
        let entries = self
            .entries
            .read()
            .map_err(|e| ZetaError::StorageError(format!("cache lock poisoned: {}", e)))?;

        Ok(entries.is_empty())
    }
}

impl Default for CoinCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for CoinCache {
    fn clone(&self) -> Self {
        Self {
            entries: Arc::clone(&self.entries),
            stats: Arc::clone(&self.stats),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn cache_insert_and_get() {
        let cache = CoinCache::new();
        let coin = create_test_coin(0);

        cache.insert(coin.clone()).unwrap();
        let retrieved = cache.get(&Hash256::from_bytes([0; 32]), 0).unwrap();
        assert_eq!(retrieved, Some(coin));
    }

    #[test]
    fn cache_miss_statistics() {
        let cache = CoinCache::new();

        let _ = cache.get(&Hash256::from_bytes([0; 32]), 999).unwrap();
        let stats = cache.stats().unwrap();
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.hits, 0);
    }

    #[test]
    fn cache_hit_statistics() {
        let cache = CoinCache::new();
        let coin = create_test_coin(0);

        cache.insert(coin).unwrap();
        let _ = cache.get(&Hash256::from_bytes([0; 32]), 0).unwrap();

        let stats = cache.stats().unwrap();
        assert_eq!(stats.hits, 1);
    }

    #[test]
    fn cache_mark_spent() {
        let cache = CoinCache::new();
        let coin = create_test_coin(0);

        cache.insert(coin).unwrap();
        cache.mark_spent(&Hash256::from_bytes([0; 32]), 0).unwrap();

        let retrieved = cache
            .get(&Hash256::from_bytes([0; 32]), 0)
            .unwrap()
            .unwrap();
        assert!(retrieved.is_spent());
    }

    #[test]
    fn cache_remove() {
        let cache = CoinCache::new();
        let coin = create_test_coin(0);

        cache.insert(coin.clone()).unwrap();
        assert_eq!(cache.len().unwrap(), 1);

        let removed = cache.remove(&Hash256::from_bytes([0; 32]), 0).unwrap();
        assert_eq!(removed, Some(coin));
        assert_eq!(cache.len().unwrap(), 0);
    }

    #[test]
    fn cache_dirty_coins() {
        let cache = CoinCache::new();
        let coin1 = create_test_coin(0);
        let coin2 = create_test_coin(1);

        cache.insert(coin1).unwrap();
        cache.insert(coin2).unwrap();

        let dirty = cache.dirty_coins().unwrap();
        assert_eq!(dirty.len(), 2);
    }

    #[test]
    fn cache_clear() {
        let cache = CoinCache::new();
        let coin = create_test_coin(0);

        cache.insert(coin).unwrap();
        assert_eq!(cache.len().unwrap(), 1);

        cache.clear().unwrap();
        assert_eq!(cache.len().unwrap(), 0);
    }
}
