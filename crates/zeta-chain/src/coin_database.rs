//! CoinDatabase provides persistence of coins using the UTXOStorage abstraction.
//!
//! CoinDatabase bridges the CoinView interface with the underlying storage backend,
//! ensuring all coins are durably persisted.

use zeta_block::Coin;
use zeta_common::hash::Hash256;
use zeta_common::result::Result;

use crate::coin_view::CoinSnapshot;
use crate::storage::{self, UTXOStorage};

/// In-memory snapshot of coin state.
struct MemoryCoinSnapshot {
    coins: Vec<Coin>,
}

impl CoinSnapshot for MemoryCoinSnapshot {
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

/// Database persistence layer for coins.
///
/// # Design
///
/// CoinDatabase uses the UTXOStorage trait to persist coins durably.
/// It implements the low-level storage operations without caching;
/// caching is handled by a separate CoinCache layer.
///
/// # Serialization
///
/// CoinDatabase converts between:
/// - `zeta_block::Coin`: Full UTXO representation (amount, height, flags, script)
/// - `storage::Coin`: Minimal storage representation (txid, index, value)
///
/// Note: Phase 3C.2 will extend storage to persist full coin data via RocksDB.
///
/// # Thread Safety
///
/// Thread-safe via underlying UTXOStorage implementation (typically RwLock or RocksDB).
pub struct CoinDatabase {
    storage: Box<dyn UTXOStorage>,
}

impl CoinDatabase {
    /// Create a new CoinDatabase with the given storage backend.
    pub fn new(storage: Box<dyn UTXOStorage>) -> Self {
        Self { storage }
    }

    /// Save a coin to persistent storage.
    pub fn save_coin(&self, coin: &Coin) -> Result<()> {
        // Validate the coin structure before persisting
        coin.validate()?;

        // Convert from zeta_block::Coin to storage::Coin
        let storage_coin = storage::Coin {
            txid: *coin.outpoint().txid(),
            index: coin.outpoint().index,
            value: coin.amount().as_u64(),
        };

        self.storage.save_coin(storage_coin)
    }

    /// Load a coin from persistent storage.
    ///
    /// # Note
    ///
    /// This currently returns None because storage::Coin only contains
    /// (txid, index, value). Full coin reconstruction requires additional data
    /// (height, coinbase flag, spent flag, script) that will be persisted in Phase 3C.2.
    pub fn load_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        // Check if coin exists in storage
        let _storage_coin = self.storage.get_coin(txid, index)?;
        // TODO: Phase 3C.2 - reconstruct full Coin from storage
        Ok(None)
    }

    /// Spend a coin (mark as spent in storage).
    pub fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()> {
        self.storage.spend_coin(txid, index)
    }

    /// Restore a spent coin (for chain reorganization).
    pub fn restore_coin(&self, coin: &Coin) -> Result<()> {
        coin.validate()?;

        // Convert from zeta_block::Coin to storage::Coin
        let storage_coin = storage::Coin {
            txid: *coin.outpoint().txid(),
            index: coin.outpoint().index,
            value: coin.amount().as_u64(),
        };

        self.storage.restore_coin(storage_coin)
    }

    /// Check if a coin exists and is unspent.
    pub fn contains(&self, txid: &Hash256, index: u32) -> Result<bool> {
        self.storage.contains(txid, index)
    }

    /// Create a snapshot of the current coin state.
    ///
    /// Note: This reads all coins into memory, so it should only be used
    /// for consistent multi-operation reads, not for large dataset queries.
    pub fn snapshot(&self) -> Result<Box<dyn CoinSnapshot>> {
        // For now, return an empty snapshot since UTXOStorage doesn't provide
        // full iteration. This can be enhanced in future phases.
        let coins = vec![];

        Ok(Box::new(MemoryCoinSnapshot { coins }))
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
    fn database_save_coin() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);

        let coin = create_test_coin(0);
        db.save_coin(&coin).unwrap();
    }

    #[test]
    fn database_spend_coin() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);

        let coin = create_test_coin(0);
        let txid = Hash256::from_bytes([0; 32]);

        db.save_coin(&coin).unwrap();
        assert!(db.contains(&txid, 0).unwrap());

        db.spend_coin(&txid, 0).unwrap();
        // After spending, coin should be removed from storage
        assert!(!db.contains(&txid, 0).unwrap());
    }

    #[test]
    fn database_restore_coin() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);

        let coin = create_test_coin(0);
        let txid = Hash256::from_bytes([0; 32]);

        db.save_coin(&coin).unwrap();
        db.spend_coin(&txid, 0).unwrap();

        db.restore_coin(&coin).unwrap();
        assert!(db.contains(&txid, 0).unwrap());
    }

    #[test]
    fn database_snapshot() {
        let storage = Box::new(MemoryUTXOStorage::new());
        let db = CoinDatabase::new(storage);

        let snapshot = db.snapshot().unwrap();
        let coins = snapshot.coins().unwrap();
        assert_eq!(coins.len(), 0);
    }
}
