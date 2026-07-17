//! Block index abstractions for ZetaCoin.
//!
//! This module provides a backend-agnostic logical index of blocks and their
//! relationships. It supports height, parent, child, ancestor, tip, and locator
//! queries while remaining fully replaceable through the `BlockIndex` trait.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::ZetaError;

use crate::Block;

/// Named metadata stored alongside an indexed block.
pub type BlockMetadata = BTreeMap<String, String>;

/// Status of a block in the index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockStatus {
    /// Block is known but has not been stored.
    Unknown,
    /// Only the header is available in the index.
    HeaderOnly,
    /// Full block contents are stored.
    Stored,
    /// Block has passed validation.
    Validated,
    /// Block is connected to the active chain.
    Connected,
    /// Block is part of the current active chain.
    Active,
    /// Block has been rejected as invalid.
    Invalid,
    /// Block is orphaned because its parent is unknown.
    Orphan,
}

/// An entry in the block index.
#[derive(Clone, Debug)]
pub struct BlockIndexEntry {
    /// Wrapped block data.
    pub block: Arc<Block>,
    /// Block hash for this entry.
    pub hash: Hash256,
    /// Parent block hash.
    pub parent_hash: Hash256,
    /// Block height.
    pub height: BlockHeight,
    /// Cumulative chain work up to this block.
    pub total_work: u128,
    /// Block timestamp.
    pub timestamp: Timestamp,
    /// Block difficulty target.
    pub difficulty_target: u32,
    /// Block status.
    pub status: BlockStatus,
    /// Direct children hashes.
    pub children: Vec<Hash256>,
    /// Optional block metadata.
    pub metadata: BlockMetadata,
}

impl BlockIndexEntry {
    /// Create a new entry from a block and its cumulative chain work.
    pub fn new(block: Arc<Block>, total_work: u128, status: BlockStatus) -> Self {
        let parent_hash = block.header.previous_hash;
        let height = block.header.height;
        let timestamp = block.header.timestamp;
        let difficulty_target = block.header.difficulty_target;
        Self {
            hash: block.block_hash(),
            block: block.clone(),
            parent_hash,
            height,
            total_work,
            timestamp,
            difficulty_target,
            status,
            children: Vec::new(),
            metadata: BlockMetadata::new(),
        }
    }

    /// Update the entry status.
    pub fn set_status(&mut self, status: BlockStatus) {
        self.status = status;
    }

    /// Add metadata to this entry.
    pub fn insert_metadata<K: Into<String>, V: Into<String>>(&mut self, key: K, value: V) {
        self.metadata.insert(key.into(), value.into());
    }
}

/// Handle to a mutable block index entry.
pub type BlockIndexEntryHandle = Arc<RwLock<BlockIndexEntry>>;

/// Trait for block index implementations.
pub trait BlockIndex: Send + Sync {
    /// Insert a block into the index.
    fn insert(&self, block: Arc<Block>, total_work: u128) -> Result<()>;

    /// Remove a block from the index.
    fn remove(&self, hash: &Hash256) -> Result<()>;

    /// Return true if the block hash is indexed.
    fn contains(&self, hash: &Hash256) -> bool;

    /// Return the entry for the specified block hash.
    fn get(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle>;

    /// Return a mutable handle to the specified entry.
    fn get_mut(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle>;

    /// Return the direct parent entry, if available.
    fn parent(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle>;

    /// Return the direct children entries.
    fn children(&self, hash: &Hash256) -> Vec<BlockIndexEntryHandle>;

    /// Return true if `ancestor` is an ancestor of `descendant`.
    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> bool;

    /// Return the entry height, if known.
    fn height(&self, hash: &Hash256) -> Option<BlockHeight>;

    /// Return the cumulative chain work for the block.
    fn chain_work(&self, hash: &Hash256) -> Option<u128>;

    /// Return the current best tip, if set.
    fn best_tip(&self) -> Option<Hash256>;

    /// Set the current best tip hash.
    fn set_best_tip(&self, tip: Hash256) -> Result<()>;

    /// Find the common ancestor between two blocks.
    fn find_common_ancestor(&self, a: &Hash256, b: &Hash256) -> Option<BlockIndexEntryHandle>;

    /// Return the path from the block to the root, inclusive.
    fn path_to_root(&self, hash: &Hash256) -> Vec<Hash256>;

    /// Build a block locator starting from the tip or a provided hash.
    fn locator(&self, start: Option<&Hash256>) -> Vec<Hash256>;

    /// Return the set of current tip hashes.
    fn tips(&self) -> Vec<Hash256>;

    /// Return the number of indexed blocks.
    fn count(&self) -> usize;

    /// Clear the index.
    fn clear(&self) -> Result<()>;

    /// Compatibility helper for legacy block lookup by hash.
    fn get_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>> {
        self.get(hash).and_then(|entry| {
            let guard = match entry.read() {
                Ok(g) => g,
                Err(_) => return None,
            };
            Some(guard.block.clone())
        })
    }

    /// Compatibility helper for legacy child lookup by previous hash.
    fn get_by_previous_hash(&self, previous_hash: &Hash256) -> Vec<Arc<Block>> {
        self.children(previous_hash)
            .into_iter()
            .filter_map(|entry| {
                let guard = match entry.read() {
                    Ok(g) => g,
                    Err(_) => return None,
                };
                Some(guard.block.clone())
            })
            .collect()
    }

    /// Compatibility helper for legacy total work lookup.
    fn get_total_work(&self, hash: &Hash256) -> Option<u128> {
        self.chain_work(hash)
    }

    /// Compatibility helper for legacy parent lookup.
    fn get_parent(&self, hash: &Hash256) -> Option<Arc<Block>> {
        self.parent(hash).and_then(|entry| {
            let guard = match entry.read() {
                Ok(g) => g,
                Err(_) => return None,
            };
            Some(guard.block.clone())
        })
    }
}

struct BlockIndexInner {
    entries: HashMap<Hash256, BlockIndexEntryHandle>,
    height_index: HashMap<u64, Vec<Hash256>>,
    tips: HashSet<Hash256>,
    best_tip: Option<Hash256>,
}

impl BlockIndexInner {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            height_index: HashMap::new(),
            tips: HashSet::new(),
            best_tip: None,
        }
    }
}

/// In-memory block index implementation.
#[derive(Clone)]
pub struct MemoryBlockIndex {
    inner: Arc<RwLock<BlockIndexInner>>,
}

impl MemoryBlockIndex {
    /// Create a new in-memory block index.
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

    /// Legacy support for block hash lookup.
    pub fn get_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>> {
        BlockIndex::get_by_hash(self, hash)
    }

    /// Legacy support for lookup by previous hash.
    pub fn get_by_previous_hash(&self, previous_hash: &Hash256) -> Vec<Arc<Block>> {
        BlockIndex::get_by_previous_hash(self, previous_hash)
    }

    /// Legacy support for parent lookup.
    pub fn get_parent(&self, hash: &Hash256) -> Option<Arc<Block>> {
        BlockIndex::get_parent(self, hash)
    }

    /// Legacy support for total work lookup.
    pub fn get_total_work(&self, hash: &Hash256) -> Option<u128> {
        BlockIndex::get_total_work(self, hash)
    }

    fn add_child_relation(
        guard: &mut BlockIndexInner,
        child_hash: Hash256,
        parent_hash: Hash256,
    ) -> Result<()> {
        if child_hash == parent_hash {
            return Err(ZetaError::ValidationError(
                "block parent hash equals block hash".into(),
            ));
        }

        if let Some(parent_entry) = guard.entries.get(&parent_hash) {
            let mut parent = parent_entry.write().map_err(|e| {
                ZetaError::InternalError(format!("block index lock poisoned: {}", e))
            })?;
            if !parent.children.contains(&child_hash) {
                parent.children.push(child_hash);
            }
            guard.tips.remove(&parent_hash);
        }

        guard.tips.insert(child_hash);
        Ok(())
    }

    fn recompute_best_tip(guard: &mut BlockIndexInner) {
        if guard.best_tip.is_some() {
            return;
        }

        let mut best: Option<(Hash256, u128)> = None;
        for hash in guard.tips.iter() {
            if let Some(entry) = guard.entries.get(hash) {
                if let Ok(entry) = entry.read() {
                    let work = entry.total_work;
                    match best {
                        Some((_, best_work)) if best_work >= work => {}
                        _ => {
                            best = Some((*hash, work));
                        }
                    }
                }
            }
        }

        guard.best_tip = best.map(|(hash, _)| hash);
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
        if guard.entries.contains_key(&hash) {
            return Err(ZetaError::ValidationError("duplicate block hash".into()));
        }

        let status = if block.is_genesis() {
            BlockStatus::Active
        } else if guard.entries.contains_key(&block.header.previous_hash) {
            BlockStatus::Stored
        } else {
            BlockStatus::Orphan
        };

        let entry = Arc::new(RwLock::new(BlockIndexEntry::new(block, total_work, status)));
        let height = entry
            .read()
            .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))?
            .height
            .as_u64();

        guard.entries.insert(hash, entry.clone());
        guard.height_index.entry(height).or_default().push(hash);
        Self::add_child_relation(
            &mut guard,
            hash,
            entry
                .read()
                .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))?
                .parent_hash,
        )?;

        if guard.best_tip.is_none() {
            guard.best_tip = Some(hash);
        }

        Ok(())
    }

    fn remove(&self, hash: &Hash256) -> Result<()> {
        let mut guard = self.write_guard()?;
        let entry = guard
            .entries
            .remove(hash)
            .ok_or_else(|| ZetaError::ValidationError("block hash not found in index".into()))?;

        let height = entry
            .read()
            .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))?
            .height
            .as_u64();

        let parent_hash = entry
            .read()
            .map_err(|e| ZetaError::InternalError(format!("block index lock poisoned: {}", e)))?
            .parent_hash;

        if let Some(vec) = guard.height_index.get_mut(&height) {
            vec.retain(|h| h != hash);
            if vec.is_empty() {
                guard.height_index.remove(&height);
            }
        }

        if let Some(parent_entry) = guard.entries.get(&parent_hash).cloned() {
            let mut parent = parent_entry.write().map_err(|e| {
                ZetaError::InternalError(format!("block index lock poisoned: {}", e))
            })?;
            parent.children.retain(|child| child != hash);
            if parent.children.is_empty() {
                guard.tips.insert(parent_hash);
            }
        }

        guard.tips.remove(hash);

        if guard.best_tip == Some(*hash) {
            guard.best_tip = None;
            Self::recompute_best_tip(&mut guard);
        }

        Ok(())
    }

    fn contains(&self, hash: &Hash256) -> bool {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return false,
        };
        guard.entries.contains_key(hash)
    }

    fn get(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle> {
        let guard = self.read_guard().ok()?;
        guard.entries.get(hash).cloned()
    }

    fn get_mut(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle> {
        self.get(hash)
    }

    fn parent(&self, hash: &Hash256) -> Option<BlockIndexEntryHandle> {
        let parent_hash = self.get(hash).and_then(|entry| {
            let guard = match entry.read() {
                Ok(g) => g,
                Err(_) => return None,
            };
            Some(guard.parent_hash)
        });
        parent_hash.and_then(|hash| self.get(&hash))
    }

    fn children(&self, hash: &Hash256) -> Vec<BlockIndexEntryHandle> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };

        let child_hashes = match guard.entries.get(hash) {
            Some(entry) => {
                let entry_guard = match entry.read() {
                    Ok(g) => g,
                    Err(_) => return Vec::new(),
                };
                entry_guard.children.clone()
            }
            None => return Vec::new(),
        };

        child_hashes
            .into_iter()
            .filter_map(|child_hash| guard.entries.get(&child_hash).cloned())
            .collect()
    }

    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> bool {
        let path = self.path_to_root(descendant);
        path.contains(ancestor)
    }

    fn height(&self, hash: &Hash256) -> Option<BlockHeight> {
        let entry = self.get(hash)?;
        let guard = entry.read().ok()?;
        Some(guard.height)
    }

    fn chain_work(&self, hash: &Hash256) -> Option<u128> {
        let entry = self.get(hash)?;
        let guard = entry.read().ok()?;
        Some(guard.total_work)
    }

    fn best_tip(&self) -> Option<Hash256> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return None,
        };
        if guard.best_tip.is_none() {
            drop(guard);
            let mut guard = match self.write_guard() {
                Ok(g) => g,
                Err(_) => return None,
            };
            Self::recompute_best_tip(&mut guard);
            guard.best_tip
        } else {
            guard.best_tip
        }
    }

    fn set_best_tip(&self, tip: Hash256) -> Result<()> {
        let mut guard = self.write_guard()?;
        if !guard.entries.contains_key(&tip) {
            return Err(ZetaError::ValidationError(
                "best tip must exist in index".into(),
            ));
        }
        guard.best_tip = Some(tip);
        Ok(())
    }

    fn find_common_ancestor(&self, a: &Hash256, b: &Hash256) -> Option<BlockIndexEntryHandle> {
        let mut ancestors = HashSet::new();
        let mut current_hash = *a;

        while let Some(entry) = self.get(&current_hash) {
            let guard = entry.read().ok()?;
            ancestors.insert(current_hash);
            if guard.height.as_u64() == 0 {
                break;
            }
            current_hash = guard.parent_hash;
        }

        let mut current_hash = *b;
        while let Some(entry) = self.get(&current_hash) {
            if ancestors.contains(&current_hash) {
                return self.get(&current_hash);
            }
            let guard = entry.read().ok()?;
            if guard.height.as_u64() == 0 {
                break;
            }
            current_hash = guard.parent_hash;
        }

        None
    }

    fn path_to_root(&self, hash: &Hash256) -> Vec<Hash256> {
        let mut path = Vec::new();
        let mut current_hash = *hash;

        while let Some(entry) = self.get(&current_hash) {
            if let Ok(entry) = entry.read() {
                path.push(current_hash);
                if entry.height.as_u64() == 0 {
                    break;
                }
                current_hash = entry.parent_hash;
            } else {
                break;
            }
        }

        path
    }

    fn locator(&self, start: Option<&Hash256>) -> Vec<Hash256> {
        let mut result = Vec::new();
        let mut current_hash = match start.copied().or_else(|| self.best_tip()) {
            Some(hash) => hash,
            None => return result,
        };

        let mut step = 1;
        let mut height = self
            .height(&current_hash)
            .unwrap_or(BlockHeight::new(0))
            .as_u64();
        while self.get(&current_hash).is_some() {
            result.push(current_hash);
            if height == 0 {
                break;
            }
            let next_height = height.saturating_sub(step);
            let next = self.ancestor_at_height(&current_hash, BlockHeight::new(next_height));
            if next.is_none() {
                break;
            }
            current_hash = next.unwrap();
            if result.len() > 10 {
                step *= 2;
            }
            height = self
                .height(&current_hash)
                .unwrap_or(BlockHeight::new(0))
                .as_u64();
        }

        result
    }

    fn tips(&self) -> Vec<Hash256> {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard.tips.iter().copied().collect()
    }

    fn count(&self) -> usize {
        let guard = match self.read_guard() {
            Ok(g) => g,
            Err(_) => return 0,
        };
        guard.entries.len()
    }

    fn clear(&self) -> Result<()> {
        let mut guard = self.write_guard()?;
        guard.entries.clear();
        guard.height_index.clear();
        guard.tips.clear();
        guard.best_tip = None;
        Ok(())
    }
}

impl MemoryBlockIndex {
    fn ancestor_at_height(&self, hash: &Hash256, height: BlockHeight) -> Option<Hash256> {
        let mut current_hash = *hash;
        while let Some(entry) = self.get(&current_hash) {
            if let Ok(entry) = entry.read() {
                if entry.height == height {
                    return Some(current_hash);
                }
                if entry.height.as_u64() == 0 {
                    break;
                }
                current_hash = entry.parent_hash;
            } else {
                break;
            }
        }
        None
    }
}

impl fmt::Display for BlockStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::BlockHeader;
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
    fn builder_creates_index() {
        let index = MemoryBlockIndex::new();
        assert_eq!(index.count(), 0);
    }

    #[test]
    fn insert_and_get_block() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        index.insert(genesis.clone(), 1).unwrap();

        assert!(index.contains(&genesis.block_hash()));
        assert_eq!(index.count(), 1);
        assert_eq!(
            index.height(&genesis.block_hash()),
            Some(BlockHeight::new(0))
        );
        assert_eq!(index.chain_work(&genesis.block_hash()), Some(1));
    }

    #[test]
    fn children_and_parent_relations_are_tracked() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let child = sample_block(1, genesis.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(child.clone(), 2).unwrap();

        let children = index.children(&genesis.block_hash());
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].read().unwrap().hash, child.block_hash());
        assert_eq!(
            index
                .parent(&child.block_hash())
                .unwrap()
                .read()
                .unwrap()
                .hash,
            genesis.block_hash()
        );
    }

    #[test]
    fn duplicate_block_is_rejected() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        index.insert(genesis.clone(), 1).unwrap();
        assert!(index.insert(genesis.clone(), 1).is_err());
    }

    #[test]
    fn orphan_block_stays_orphan_until_parent_present() {
        let index = MemoryBlockIndex::new();
        let orphan = sample_block(1, Hash256::from([9u8; 32]));
        index.insert(orphan.clone(), 1).unwrap();
        let entry = index.get(&orphan.block_hash()).unwrap();
        assert_eq!(entry.read().unwrap().status, BlockStatus::Orphan);
    }

    #[test]
    fn remove_block_updates_tip_and_parent_children() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let child = sample_block(1, genesis.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(child.clone(), 2).unwrap();
        index.remove(&child.block_hash()).unwrap();

        assert!(!index.contains(&child.block_hash()));
        assert!(index.tips().contains(&genesis.block_hash()));
        assert_eq!(index.count(), 1);
    }

    #[test]
    fn find_common_ancestor_returns_shared_parent() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let a1 = sample_block(1, genesis.block_hash());
        let a2 = sample_block(2, a1.block_hash());
        let fork = sample_block(2, genesis.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(a1.clone(), 2).unwrap();
        index.insert(a2.clone(), 3).unwrap();
        index.insert(fork.clone(), 3).unwrap();

        let ancestor = index
            .find_common_ancestor(&a2.block_hash(), &fork.block_hash())
            .unwrap();
        assert_eq!(ancestor.read().unwrap().hash, genesis.block_hash());
    }

    #[test]
    fn locator_returns_progressive_hashes() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let child = sample_block(1, genesis.block_hash());
        let grandchild = sample_block(2, child.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(child.clone(), 2).unwrap();
        index.insert(grandchild.clone(), 3).unwrap();

        let locator = index.locator(Some(&grandchild.block_hash()));
        assert!(!locator.is_empty());
        assert_eq!(locator[0], grandchild.block_hash());
    }

    #[test]
    fn clear_resets_index() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        index.insert(genesis.clone(), 1).unwrap();
        index.clear().unwrap();
        assert_eq!(index.count(), 0);
        assert!(index.tips().is_empty());
    }
}
