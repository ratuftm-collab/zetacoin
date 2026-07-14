//! In-memory block index and fast lookup abstractions.
//!
//! This module provides a backend-agnostic index for block lookup by hash,
//! height, and previous hash. The implementation is optimized for read-heavy
//! chain operations and uses `Arc<Block>` to avoid unnecessary cloning.

use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::ZetaError;

use crate::Block;

/// Trait for block index abstractions used by the chain engine.
pub trait BlockIndex: Send + Sync {
    /// Insert a block into the index along with its cumulative chain work.
    fn insert(&self, block: Arc<Block>, total_work: u128) -> Result<()>;

    /// Return a block by its hash, if known.
    fn get_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>>;

    /// Return all blocks at a given height.
    fn get_by_height(&self, height: BlockHeight) -> Vec<Arc<Block>>;

    /// Return all blocks whose previous hash equals the provided hash.
    fn get_by_previous_hash(&self, previous_hash: &Hash256) -> Vec<Arc<Block>>;

    /// Return the cumulative total work for the block identified by `hash`.
    fn get_total_work(&self, hash: &Hash256) -> Option<u128>;

    /// Return true if the block hash is already indexed.
    fn contains(&self, hash: &Hash256) -> bool;

    /// Return the parent block of the provided block, if available.
    fn get_parent(&self, block: &Block) -> Option<Arc<Block>>;
}

struct BlockIndexInner {
    blocks: HashMap<Hash256, Arc<Block>>,
    height_index: HashMap<u64, Vec<Hash256>>,
    children_index: HashMap<Hash256, Vec<Hash256>>,
    total_work: HashMap<Hash256, u128>,
}

impl BlockIndexInner {
    fn new() -> Self {
        Self {
            blocks: HashMap::new(),
            height_index: HashMap::new(),
            children_index: HashMap::new(),
            total_work: HashMap::new(),
        }
    }
}

/// Memory-backed block index implementation.
#[derive(Clone)]
pub struct MemoryBlockIndex {
    inner: Arc<RwLock<BlockIndexInner>>,
}

impl MemoryBlockIndex {
    /// Create a new empty block index.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(BlockIndexInner::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, BlockIndexInner>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, BlockIndexInner>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))
    }
}

impl Default for MemoryBlockIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockIndex for MemoryBlockIndex {
    fn insert(&self, block: Arc<Block>, total_work: u128) -> Result<()> {
        let mut guard = self.write_guard()?;
        let hash = block.block_hash();
        if guard.blocks.contains_key(&hash) {
            return Err(ZetaError::ValidationError("duplicate block hash".into()));
        }
        guard.total_work.insert(hash, total_work);
        guard.blocks.insert(hash, block.clone());
        guard
            .height_index
            .entry(block.header.height.as_u64())
            .or_default()
            .push(hash);
        guard
            .children_index
            .entry(block.header.previous_hash)
            .or_default()
            .push(hash);
        Ok(())
    }

    fn get_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>> {
        let guard = self.read_guard().ok()?;
        guard.blocks.get(hash).cloned()
    }

    fn get_by_height(&self, height: BlockHeight) -> Vec<Arc<Block>> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard
            .height_index
            .get(&height.as_u64())
            .map(|hashes| {
                hashes
                    .iter()
                    .filter_map(|h| guard.blocks.get(h).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn get_by_previous_hash(&self, previous_hash: &Hash256) -> Vec<Arc<Block>> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard
            .children_index
            .get(previous_hash)
            .map(|hashes| {
                hashes
                    .iter()
                    .filter_map(|h| guard.blocks.get(h).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn get_total_work(&self, hash: &Hash256) -> Option<u128> {
        let guard = self.read_guard().ok()?;
        guard.total_work.get(hash).copied()
    }

    fn contains(&self, hash: &Hash256) -> bool {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return false,
        };
        guard.blocks.contains_key(hash)
    }

    fn get_parent(&self, block: &Block) -> Option<Arc<Block>> {
        self.get_by_hash(&block.header.previous_hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::BlockHeader;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::network::Network;
    use zeta_common::timestamp::Timestamp;

    fn sample_block(height: u64, previous_hash: Hash256) -> Arc<Block> {
        let txs = vec![Hash256::from([height as u8; 32])];
        let merkle = zeta_merkle::merkle_root(&txs).unwrap();
        let header = BlockHeader::new(
            1,
            previous_hash,
            merkle,
            Timestamp::from_secs(1_600_000_000 + height),
            1,
            0,
            BlockHeight::new(height),
            Network::Devnet,
            vec![],
        )
        .unwrap();
        Arc::new(Block::new(header, txs, vec![]).unwrap())
    }

    #[test]
    fn index_insert_and_lookup() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let work = 1;
        index.insert(genesis.clone(), work).unwrap();
        assert!(index.contains(&genesis.block_hash()));
        assert_eq!(
            index
                .get_by_hash(&genesis.block_hash())
                .unwrap()
                .block_hash(),
            genesis.block_hash()
        );
        assert_eq!(index.get_by_height(BlockHeight::new(0)).len(), 1);
        assert_eq!(index.get_total_work(&genesis.block_hash()), Some(work));
    }

    #[test]
    fn index_children_lookup() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let child = sample_block(1, genesis.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(child.clone(), 2).unwrap();
        let children = index.get_by_previous_hash(&genesis.block_hash());
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].block_hash(), child.block_hash());
    }
}
