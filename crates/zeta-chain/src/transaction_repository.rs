//! Transaction repository abstraction for ZetaCoin.
//!
//! This module defines backend-independent transaction storage and repository
//! abstractions used by the block connector and future transaction-oriented
//! services.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_block::Transaction;
use zeta_common::result::Result;
use zeta_common::types::TransactionId;
use zeta_common::ZetaError;

/// Batch handle for transaction writes.
///
/// Transaction repositories may use this abstraction to group multiple writes
/// and apply them atomically on commit or discard them on rollback.
pub trait TransactionBatch: Send + Sync {
    /// Save a transaction within the batch.
    fn save_transaction(&self, txid: TransactionId, transaction: Transaction) -> Result<()>;

    /// Remove a transaction within the batch.
    fn remove_transaction(&self, txid: &TransactionId) -> Result<()>;

    /// Commit the batched writes.
    fn commit(&self) -> Result<()>;

    /// Rollback the batched writes.
    fn rollback(&self) -> Result<()>;
}

/// Storage trait for transaction persistence backends.
///
/// This trait is intentionally minimal and backend-agnostic. It can be used by
/// repository implementations and future RocksDB backends.
pub trait TransactionStorage: Send + Sync {
    /// Save a transaction.
    fn save_transaction(&self, txid: TransactionId, transaction: Transaction) -> Result<()>;

    /// Load a transaction by id.
    fn load_transaction(&self, txid: &TransactionId) -> Result<Option<Transaction>>;

    /// Remove a transaction by id.
    fn remove_transaction(&self, txid: &TransactionId) -> Result<()>;

    /// Check whether a transaction is present.
    fn contains_transaction(&self, txid: &TransactionId) -> Result<bool>;

    /// Begin a write batch.
    fn begin_batch(&self) -> Result<Box<dyn TransactionBatch>> {
        Ok(Box::new(MemoryTransactionBatch::new()))
    }
}

/// High-level transaction repository abstraction.
///
/// This trait is intended for services that need bulk transaction operations and
/// flush semantics without depending on a particular backend.
pub trait TransactionRepository: TransactionStorage {
    /// Save many transactions atomically.
    fn save_many(&self, transactions: Vec<(TransactionId, Transaction)>) -> Result<()>;

    /// Load many transactions at once.
    fn load_many(&self, txids: &[TransactionId]) -> Result<Vec<Option<Transaction>>>;

    /// Remove many transactions.
    fn remove_many(&self, txids: &[TransactionId]) -> Result<()>;

    /// Count stored transactions.
    fn transaction_count(&self) -> Result<usize>;

    /// Flush any pending repository state to storage.
    fn flush(&self) -> Result<()>;
}

/// In-memory transaction repository backed by a thread-safe hash map.
///
/// This implementation is suitable for unit tests and for early architecture
/// validation. It exposes the same repository interface as future persistent
/// backends.
#[derive(Clone)]
pub struct MemoryTransactionRepository {
    inner: Arc<RwLock<HashMap<TransactionId, Transaction>>>,
}

impl MemoryTransactionRepository {
    /// Create a new memory-backed transaction repository.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, HashMap<TransactionId, Transaction>>> {
        self.inner.read().map_err(|e| {
            ZetaError::StorageError(format!("transaction repository lock poisoned: {}", e))
        })
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, HashMap<TransactionId, Transaction>>> {
        self.inner.write().map_err(|e| {
            ZetaError::StorageError(format!("transaction repository lock poisoned: {}", e))
        })
    }
}

impl Default for MemoryTransactionRepository {
    fn default() -> Self {
        Self::new()
    }
}

impl TransactionStorage for MemoryTransactionRepository {
    fn save_transaction(&self, txid: TransactionId, transaction: Transaction) -> Result<()> {
        let mut guard = self.write_guard()?;
        if guard.contains_key(&txid) {
            return Err(ZetaError::ValidationError(
                "transaction already exists".into(),
            ));
        }
        guard.insert(txid, transaction);
        Ok(())
    }

    fn load_transaction(&self, txid: &TransactionId) -> Result<Option<Transaction>> {
        let guard = self.read_guard()?;
        Ok(guard.get(txid).cloned())
    }

    fn remove_transaction(&self, txid: &TransactionId) -> Result<()> {
        let mut guard = self.write_guard()?;
        guard.remove(txid);
        Ok(())
    }

    fn contains_transaction(&self, txid: &TransactionId) -> Result<bool> {
        let guard = self.read_guard()?;
        Ok(guard.contains_key(txid))
    }
}

impl TransactionRepository for MemoryTransactionRepository {
    fn save_many(&self, transactions: Vec<(TransactionId, Transaction)>) -> Result<()> {
        let mut guard = self.write_guard()?;
        let mut seen = HashSet::new();
        for (txid, _) in &transactions {
            if !seen.insert(*txid) {
                return Err(ZetaError::ValidationError(
                    "duplicate transaction in batch".into(),
                ));
            }
            if guard.contains_key(txid) {
                return Err(ZetaError::ValidationError(
                    "transaction already exists".into(),
                ));
            }
        }
        for (txid, transaction) in transactions {
            guard.insert(txid, transaction);
        }
        Ok(())
    }

    fn load_many(&self, txids: &[TransactionId]) -> Result<Vec<Option<Transaction>>> {
        let guard = self.read_guard()?;
        Ok(txids.iter().map(|txid| guard.get(txid).cloned()).collect())
    }

    fn remove_many(&self, txids: &[TransactionId]) -> Result<()> {
        let mut guard = self.write_guard()?;
        for txid in txids {
            guard.remove(txid);
        }
        Ok(())
    }

    fn transaction_count(&self) -> Result<usize> {
        let guard = self.read_guard()?;
        Ok(guard.len())
    }

    fn flush(&self) -> Result<()> {
        Ok(())
    }
}

/// Memory-backed no-op batch for transaction repositories.
#[derive(Clone)]
pub struct MemoryTransactionBatch;

impl MemoryTransactionBatch {
    /// Create a new memory transaction batch.
    pub fn new() -> Self {
        MemoryTransactionBatch
    }
}

impl Default for MemoryTransactionBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl TransactionBatch for MemoryTransactionBatch {
    fn save_transaction(&self, _txid: TransactionId, _transaction: Transaction) -> Result<()> {
        Ok(())
    }

    fn remove_transaction(&self, _txid: &TransactionId) -> Result<()> {
        Ok(())
    }

    fn commit(&self) -> Result<()> {
        Ok(())
    }

    fn rollback(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use zeta_block::transaction::{Transaction, TransactionInput, TransactionOutput};
    use zeta_common::types::TransactionId;

    fn sample_transaction() -> Transaction {
        Transaction::new(
            1,
            vec![TransactionInput {
                prev_tx_hash: TransactionId::from([0; 32]),
                prev_output_index: 0,
                script: vec![],
            }],
            vec![TransactionOutput {
                value: 100,
                recipient: TransactionId::from([1; 32]),
                script: vec![],
            }],
            0,
        )
    }

    #[test]
    fn memory_repository_save_and_load_transaction() {
        let repo = MemoryTransactionRepository::new();
        let txid = TransactionId::from([0x11; 32]);
        let tx = sample_transaction();
        repo.save_transaction(txid, tx.clone()).unwrap();
        let loaded = repo.load_transaction(&txid).unwrap();
        assert_eq!(loaded, Some(tx));
    }

    #[test]
    fn memory_repository_contains_transaction() {
        let repo = MemoryTransactionRepository::new();
        let txid = TransactionId::from([0x22; 32]);
        assert!(!repo.contains_transaction(&txid).unwrap());
        repo.save_transaction(txid, sample_transaction()).unwrap();
        assert!(repo.contains_transaction(&txid).unwrap());
    }

    #[test]
    fn memory_repository_save_many_and_load_many() {
        let repo = MemoryTransactionRepository::new();
        let tx1 = TransactionId::from([0x01; 32]);
        let tx2 = TransactionId::from([0x02; 32]);
        let t1 = sample_transaction();
        let t2 = sample_transaction();
        repo.save_many(vec![(tx1, t1.clone()), (tx2, t2.clone())])
            .unwrap();
        let loaded = repo.load_many(&[tx1, tx2]).unwrap();
        assert_eq!(loaded, vec![Some(t1), Some(t2)]);
    }

    #[test]
    fn memory_repository_remove_transaction() {
        let repo = MemoryTransactionRepository::new();
        let txid = TransactionId::from([0x33; 32]);
        repo.save_transaction(txid, sample_transaction()).unwrap();
        repo.remove_transaction(&txid).unwrap();
        assert!(!repo.contains_transaction(&txid).unwrap());
    }

    #[test]
    fn memory_repository_transaction_count() {
        let repo = MemoryTransactionRepository::new();
        assert_eq!(repo.transaction_count().unwrap(), 0);
        repo.save_transaction(TransactionId::from([0x44; 32]), sample_transaction())
            .unwrap();
        assert_eq!(repo.transaction_count().unwrap(), 1);
    }

    #[test]
    fn memory_repository_begin_batch() {
        let repo = MemoryTransactionRepository::new();
        let batch = repo.begin_batch().unwrap();
        batch.commit().unwrap();
    }

    #[test]
    fn memory_repository_is_thread_safe() {
        let repo = Arc::new(MemoryTransactionRepository::new());
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let repo = repo.clone();
                std::thread::spawn(move || {
                    let txid = TransactionId::from([i as u8; 32]);
                    repo.save_transaction(txid, sample_transaction()).unwrap();
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(repo.transaction_count().unwrap(), 4);
    }
}
