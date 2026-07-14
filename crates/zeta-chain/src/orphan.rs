//! Orphan block pool abstractions and in-memory implementation.
//!
//! The orphan pool temporarily stores blocks whose parent block has not yet been
//! imported. When the missing parent arrives, the pool allows the chain manager
//! to reconnect dependent blocks automatically.

use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::hash::Hash256;
use zeta_common::result::Result;
use zeta_common::ZetaError;

use crate::Block;

/// Orphan block pool abstraction.
pub trait OrphanPool: Send + Sync {
    /// Add an orphan block to the pool.
    fn add(&self, block: Arc<Block>) -> Result<()>;

    /// Return true if the pool already contains the given block hash.
    fn contains(&self, hash: &Hash256) -> bool;

    /// Remove and return orphan blocks whose parent hash matches `parent_hash`.
    fn take_children(&self, parent_hash: &Hash256) -> Vec<Arc<Block>>;

    /// Remove a block from the pool by its hash.
    fn remove(&self, hash: &Hash256) -> Option<Arc<Block>>;
}

struct OrphanPoolInner {
    orphans: HashMap<Hash256, Arc<Block>>,
    children_index: HashMap<Hash256, Vec<Hash256>>,
}

impl OrphanPoolInner {
    fn new() -> Self {
        Self {
            orphans: HashMap::new(),
            children_index: HashMap::new(),
        }
    }
}

/// Memory-backed orphan pool implementation.
#[derive(Clone)]
pub struct MemoryOrphanPool {
    inner: Arc<RwLock<OrphanPoolInner>>,
}

impl MemoryOrphanPool {
    /// Create a new empty orphan pool.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(OrphanPoolInner::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, OrphanPoolInner>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::InternalError(format!("orphan pool lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, OrphanPoolInner>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::InternalError(format!("orphan pool lock poisoned: {}", e)))
    }
}

impl Default for MemoryOrphanPool {
    fn default() -> Self {
        Self::new()
    }
}

impl OrphanPool for MemoryOrphanPool {
    fn add(&self, block: Arc<Block>) -> Result<()> {
        let mut guard = self.write_guard()?;
        let hash = block.block_hash();
        if guard.orphans.contains_key(&hash) {
            return Err(ZetaError::ValidationError("duplicate orphan block".into()));
        }
        guard
            .children_index
            .entry(block.header.previous_hash)
            .or_default()
            .push(hash);
        guard.orphans.insert(hash, block);
        Ok(())
    }

    fn contains(&self, hash: &Hash256) -> bool {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return false,
        };
        guard.orphans.contains_key(hash)
    }

    fn take_children(&self, parent_hash: &Hash256) -> Vec<Arc<Block>> {
        let mut guard = match self.write_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        let children = guard.children_index.remove(parent_hash).unwrap_or_default();
        let mut results = Vec::with_capacity(children.len());
        for child_hash in children {
            if let Some(block) = guard.orphans.remove(&child_hash) {
                results.push(block);
            }
        }
        results
    }

    fn remove(&self, hash: &Hash256) -> Option<Arc<Block>> {
        let mut guard = self.write_guard().ok()?;
        if let Some(block) = guard.orphans.remove(hash) {
            let parent = block.header.previous_hash;
            if let Some(children) = guard.children_index.get_mut(&parent) {
                children.retain(|h| h != hash);
                if children.is_empty() {
                    guard.children_index.remove(&parent);
                }
            }
            Some(block)
        } else {
            None
        }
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
    fn orphan_pool_add_and_reconnect() {
        let pool = MemoryOrphanPool::new();
        let parent = Hash256::from([0u8; 32]);
        let child = sample_block(1, parent);
        pool.add(child.clone()).unwrap();
        assert!(pool.contains(&child.block_hash()));
        let reconnect = pool.take_children(&parent);
        assert_eq!(reconnect.len(), 1);
        assert_eq!(reconnect[0].block_hash(), child.block_hash());
    }

    #[test]
    fn remove_orphan_block() {
        let pool = MemoryOrphanPool::new();
        let parent = Hash256::from([0u8; 32]);
        let child = sample_block(1, parent);
        pool.add(child.clone()).unwrap();
        assert!(pool.remove(&child.block_hash()).is_some());
        assert!(!pool.contains(&child.block_hash()));
        assert!(pool.take_children(&parent).is_empty());
    }
}
