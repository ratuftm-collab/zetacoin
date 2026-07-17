//! Storage abstraction layer for ZetaCoin.
//!
//! This module defines backend-agnostic traits for blockchain storage and
//! provides an in-memory implementation used for testing and development.
//!
//! Design goals:
//! - All storage surfaces are trait-based and Send+Sync so backends can be
//!   swapped without touching higher-level logic.
//! - Memory backends are thread-safe and use Arc<RwLock<...>> internally.
//! - A lightweight write-batch abstraction is provided so persistent backends
//!   can implement atomic batched writes later without changing public APIs.

use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::ZetaError;

use crate::block::Block;
use crate::header::BlockHeader;
use crate::index::BlockIndex;
use zeta_common::traits::Hashable;

// -----------------------------
// Batch foundation
// -----------------------------

/// Minimal batch handle abstraction. Implementations may record operations and
/// apply them atomically on `commit` or discard them on `rollback`.
pub trait WriteBatch: Send + Sync {
    /// Commit the batch atomically.
    fn commit(&self) -> Result<()>;

    /// Rollback/discard the batch.
    fn rollback(&self) -> Result<()>;
}

/// In-memory no-op batch used by memory backends. It records nothing and
/// commit/rollback succeed. Provides a stable API surface for future
/// persistent batches.
#[derive(Clone)]
pub struct MemoryWriteBatch;

impl MemoryWriteBatch {
    /// Create a new in-memory write batch.
    pub fn new() -> Self {
        MemoryWriteBatch
    }
}

impl Default for MemoryWriteBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl WriteBatch for MemoryWriteBatch {
    fn commit(&self) -> Result<()> {
        Ok(())
    }
    fn rollback(&self) -> Result<()> {
        Ok(())
    }
}

// -----------------------------
// Block storage
// -----------------------------

/// Trait for block storage backends.
pub trait BlockStorage: Send + Sync {
    /// Save block into storage.
    fn save_block(&self, block: Arc<Block>) -> Result<()>;

    /// Load block by hash. Returns Ok(None) if not found.
    fn load_block(&self, hash: &Hash256) -> Result<Option<Arc<Block>>>;

    /// Delete stored block by hash.
    fn delete_block(&self, hash: &Hash256) -> Result<()>;

    /// Return true if the block is present in storage.
    fn has_block(&self, hash: &Hash256) -> Result<bool>;

    /// Convenience: get block by hash (cloned Option) — same as load_block.
    fn get_block_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>> {
        self.load_block(hash).ok().flatten()
    }

    /// Get blocks at specific height.
    fn get_block_by_height(&self, height: BlockHeight) -> Vec<Arc<Block>>;

    /// Begin a write batch. Default memory backend returns a no-op batch.
    fn begin_batch(&self) -> Result<Box<dyn WriteBatch>> {
        Ok(Box::new(MemoryWriteBatch::new()))
    }
}

/// Memory-backed block storage.
#[derive(Clone)]
pub struct MemoryBlockStorage {
    inner: Arc<RwLock<MemoryBlockStorageInner>>,
}

struct MemoryBlockStorageInner {
    by_hash: HashMap<Hash256, Arc<Block>>,
    by_height: HashMap<u64, Vec<Hash256>>,
}

impl MemoryBlockStorageInner {
    fn new() -> Self {
        Self {
            by_hash: HashMap::new(),
            by_height: HashMap::new(),
        }
    }
}

impl MemoryBlockStorage {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(MemoryBlockStorageInner::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, MemoryBlockStorageInner>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::StorageError(format!("block storage lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, MemoryBlockStorageInner>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::StorageError(format!("block storage lock poisoned: {}", e)))
    }
}

impl Default for MemoryBlockStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockStorage for MemoryBlockStorage {
    fn save_block(&self, block: Arc<Block>) -> Result<()> {
        let mut g = self.write_guard()?;
        let h = block.block_hash();
        if g.by_hash.contains_key(&h) {
            return Err(ZetaError::ValidationError("duplicate block".into()));
        }
        g.by_hash.insert(h, block.clone());
        g.by_height
            .entry(block.header.height.as_u64())
            .or_default()
            .push(h);
        Ok(())
    }

    fn load_block(&self, hash: &Hash256) -> Result<Option<Arc<Block>>> {
        let g = self.read_guard()?;
        Ok(g.by_hash.get(hash).cloned())
    }

    fn delete_block(&self, hash: &Hash256) -> Result<()> {
        let mut g = self.write_guard()?;
        if g.by_hash.remove(hash).is_none() {
            return Err(ZetaError::StorageError("block not found".into()));
        }
        // remove from height index (linear search acceptable for prototype)
        g.by_height
            .values_mut()
            .for_each(|v| v.retain(|hh| hh != hash));
        Ok(())
    }

    fn has_block(&self, hash: &Hash256) -> Result<bool> {
        let g = self.read_guard()?;
        Ok(g.by_hash.contains_key(hash))
    }

    fn get_block_by_height(&self, height: BlockHeight) -> Vec<Arc<Block>> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard
            .by_height
            .get(&height.as_u64())
            .map(|hashes| {
                hashes
                    .iter()
                    .filter_map(|h| guard.by_hash.get(h).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

// -----------------------------
// Header storage
// -----------------------------

/// Header storage trait.
pub trait HeaderStorage: Send + Sync {
    fn save_header(&self, header: BlockHeader) -> Result<()>;
    fn load_header(&self, hash: &Hash256) -> Result<Option<BlockHeader>>;
    fn get_tip(&self) -> Result<Option<BlockHeader>>;
    fn get_header_by_height(&self, height: BlockHeight) -> Vec<BlockHeader>;
    fn begin_batch(&self) -> Result<Box<dyn WriteBatch>> {
        Ok(Box::new(MemoryWriteBatch::new()))
    }
}

/// Memory-backed header storage. Headers are stored by hash and by height.
#[derive(Clone)]
pub struct MemoryHeaderStorage {
    inner: Arc<RwLock<MemoryHeaderStorageInner>>,
}

struct MemoryHeaderStorageInner {
    by_hash: HashMap<Hash256, BlockHeader>,
    by_height: HashMap<u64, Vec<Hash256>>,
}

impl MemoryHeaderStorageInner {
    fn new() -> Self {
        Self {
            by_hash: HashMap::new(),
            by_height: HashMap::new(),
        }
    }
}

impl MemoryHeaderStorage {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(MemoryHeaderStorageInner::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, MemoryHeaderStorageInner>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::StorageError(format!("header storage lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, MemoryHeaderStorageInner>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::StorageError(format!("header storage lock poisoned: {}", e)))
    }
}

impl Default for MemoryHeaderStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl HeaderStorage for MemoryHeaderStorage {
    fn save_header(&self, header: BlockHeader) -> Result<()> {
        let mut g = self.write_guard()?;
        let h = header.hash();
        if g.by_hash.contains_key(&h) {
            return Err(ZetaError::ValidationError("duplicate header".into()));
        }
        g.by_hash.insert(h, header.clone());
        g.by_height
            .entry(header.height.as_u64())
            .or_default()
            .push(h);
        Ok(())
    }

    fn load_header(&self, hash: &Hash256) -> Result<Option<BlockHeader>> {
        let g = self.read_guard()?;
        Ok(g.by_hash.get(hash).cloned())
    }

    fn get_tip(&self) -> Result<Option<BlockHeader>> {
        let g = self.read_guard()?;
        // tip = max height header
        let max = g.by_height.keys().max().copied();
        if let Some(h) = max {
            let hashes = g.by_height.get(&h).cloned().unwrap_or_default();
            if let Some(first) = hashes.first() {
                return Ok(g.by_hash.get(first).cloned());
            }
        }
        Ok(None)
    }

    fn get_header_by_height(&self, height: BlockHeight) -> Vec<BlockHeader> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard
            .by_height
            .get(&height.as_u64())
            .map(|hashes| {
                hashes
                    .iter()
                    .filter_map(|h| guard.by_hash.get(h).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

// -----------------------------
// Block index storage (thin wrapper around existing BlockIndex trait)
// -----------------------------

/// Trait for block index storage. This intentionally mirrors the BlockIndex
/// trait so indexing backends can be introduced that persist the index.
pub trait BlockIndexStorage: Send + Sync {
    fn save_index(&self, block: Arc<Block>, total_work: u128) -> Result<()>;
    fn load_index(&self, hash: &Hash256) -> Result<Option<Arc<Block>>>;
    fn children(&self, hash: &Hash256) -> Vec<Arc<Block>>;
    fn parent(&self, block: &Block) -> Option<Arc<Block>>;
}

impl BlockIndexStorage for crate::index::MemoryBlockIndex {
    fn save_index(&self, block: Arc<Block>, total_work: u128) -> Result<()> {
        self.insert(block, total_work)
    }
    fn load_index(&self, hash: &Hash256) -> Result<Option<Arc<Block>>> {
        Ok(self.get_by_hash(hash))
    }
    fn children(&self, hash: &Hash256) -> Vec<Arc<Block>> {
        self.get_by_previous_hash(hash)
    }
    fn parent(&self, block: &Block) -> Option<Arc<Block>> {
        self.get_parent(&block.block_hash())
    }
}

// -----------------------------
// UTXO storage
// -----------------------------

/// Minimal coin representation used by the UTXO storage trait.
#[derive(Clone, Debug)]
pub struct Coin {
    pub txid: Hash256,
    pub index: u32,
    pub value: u64,
}

/// Trait for UTXO storage/backends. This is intentionally minimal and can be
/// extended in Phase 3C.2 when UTXO semantics are finalized.
pub trait UTXOStorage: Send + Sync {
    fn save_coin(&self, coin: Coin) -> Result<()>;
    fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()>;
    fn restore_coin(&self, coin: Coin) -> Result<()>;
    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>>;
    fn contains(&self, txid: &Hash256, index: u32) -> Result<bool>;
}

#[derive(Clone)]
pub struct MemoryUTXOStorage {
    inner: Arc<RwLock<HashMap<(Hash256, u32), Coin>>>,
}

impl MemoryUTXOStorage {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, HashMap<(Hash256, u32), Coin>>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::StorageError(format!("utxo storage lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, HashMap<(Hash256, u32), Coin>>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::StorageError(format!("utxo storage lock poisoned: {}", e)))
    }
}

impl Default for MemoryUTXOStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl UTXOStorage for MemoryUTXOStorage {
    fn save_coin(&self, coin: Coin) -> Result<()> {
        let mut g = self.write_guard()?;
        let key = (coin.txid, coin.index);
        if g.contains_key(&key) {
            return Err(ZetaError::ValidationError("coin already exists".into()));
        }
        g.insert(key, coin);
        Ok(())
    }

    fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()> {
        let mut g = self.write_guard()?;
        let key = (*txid, index);
        if g.remove(&key).is_none() {
            return Err(ZetaError::StorageError("coin not found".into()));
        }
        Ok(())
    }

    fn restore_coin(&self, coin: Coin) -> Result<()> {
        let mut g = self.write_guard()?;
        let key = (coin.txid, coin.index);
        g.insert(key, coin);
        Ok(())
    }

    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<Coin>> {
        let g = self.read_guard()?;
        Ok(g.get(&(*txid, index)).cloned())
    }

    fn contains(&self, txid: &Hash256, index: u32) -> Result<bool> {
        let g = self.read_guard()?;
        Ok(g.contains_key(&(*txid, index)))
    }
}

// -----------------------------
// Undo storage
// -----------------------------

/// Undo record placeholder. Concrete undo semantics are out of scope for
/// Phase 3C.1; this type serves as a serializable container for undo data.
#[derive(Clone, Debug)]
pub struct UndoRecord {
    pub data: Vec<u8>,
}

pub trait UndoStorage: Send + Sync {
    fn save_undo(&self, block_hash: Hash256, undo: UndoRecord) -> Result<()>;
    fn load_undo(&self, block_hash: &Hash256) -> Result<Option<UndoRecord>>;
    fn delete_undo(&self, block_hash: &Hash256) -> Result<()>;
}

#[derive(Clone)]
pub struct MemoryUndoStorage {
    inner: Arc<RwLock<HashMap<Hash256, UndoRecord>>>,
}

impl MemoryUndoStorage {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, HashMap<Hash256, UndoRecord>>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::StorageError(format!("undo storage lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, HashMap<Hash256, UndoRecord>>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::StorageError(format!("undo storage lock poisoned: {}", e)))
    }
}

impl Default for MemoryUndoStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoStorage for MemoryUndoStorage {
    fn save_undo(&self, block_hash: Hash256, undo: UndoRecord) -> Result<()> {
        let mut g = self.write_guard()?;
        g.insert(block_hash, undo);
        Ok(())
    }

    fn load_undo(&self, block_hash: &Hash256) -> Result<Option<UndoRecord>> {
        let g = self.read_guard()?;
        Ok(g.get(block_hash).cloned())
    }

    fn delete_undo(&self, block_hash: &Hash256) -> Result<()> {
        let mut g = self.write_guard()?;
        g.remove(block_hash);
        Ok(())
    }
}

// -----------------------------
// Metadata storage
// -----------------------------

/// Minimal metadata struct returned by metadata storage
#[derive(Clone, Debug)]
pub struct ChainMetadata {
    pub best_hash: Hash256,
    pub best_height: BlockHeight,
    pub total_work: u128,
}

pub trait MetadataStorage: Send + Sync {
    fn save_best_hash(&self, hash: Hash256) -> Result<()>;
    fn save_best_height(&self, height: BlockHeight) -> Result<()>;
    fn save_chain_work(&self, work: u128) -> Result<()>;
    fn load_metadata(&self) -> Result<Option<ChainMetadata>>;
}

#[derive(Clone)]
pub struct MemoryMetadataStorage {
    inner: Arc<RwLock<Option<ChainMetadata>>>,
}

impl MemoryMetadataStorage {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(None)),
        }
    }
}

impl Default for MemoryMetadataStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl MetadataStorage for MemoryMetadataStorage {
    fn save_best_hash(&self, hash: Hash256) -> Result<()> {
        let mut g = self.inner.write().map_err(|e| {
            ZetaError::StorageError(format!("metadata storage lock poisoned: {}", e))
        })?;
        if g.is_none() {
            *g = Some(ChainMetadata {
                best_hash: hash,
                best_height: BlockHeight::new(0),
                total_work: 0,
            });
        } else if let Some(ref mut m) = *g {
            m.best_hash = hash;
        }
        Ok(())
    }

    fn save_best_height(&self, height: BlockHeight) -> Result<()> {
        let mut g = self.inner.write().map_err(|e| {
            ZetaError::StorageError(format!("metadata storage lock poisoned: {}", e))
        })?;
        if g.is_none() {
            *g = Some(ChainMetadata {
                best_hash: Hash256::from([0u8; 32]),
                best_height: height,
                total_work: 0,
            });
        } else if let Some(ref mut m) = *g {
            m.best_height = height;
        }
        Ok(())
    }

    fn save_chain_work(&self, work: u128) -> Result<()> {
        let mut g = self.inner.write().map_err(|e| {
            ZetaError::StorageError(format!("metadata storage lock poisoned: {}", e))
        })?;
        if g.is_none() {
            *g = Some(ChainMetadata {
                best_hash: Hash256::from([0u8; 32]),
                best_height: BlockHeight::new(0),
                total_work: work,
            });
        } else if let Some(ref mut m) = *g {
            m.total_work = work;
        }
        Ok(())
    }

    fn load_metadata(&self) -> Result<Option<ChainMetadata>> {
        let g = self.inner.read().map_err(|e| {
            ZetaError::StorageError(format!("metadata storage lock poisoned: {}", e))
        })?;
        Ok(g.clone())
    }
}
