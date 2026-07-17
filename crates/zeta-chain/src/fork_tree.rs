//! Fork tree support for ZetaCoin.
//!
//! This module implements a lightweight fork tree capable of tracking competing
//! branches, active chains, and tip sets. It is designed as a foundation for
//! chain selection and reorganization logic.

use std::collections::{HashMap, HashSet};
use std::fmt;

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::ZetaError;

/// Fork tree trait abstraction.
pub trait ForkTreeTrait: Send + Sync {
    /// Return a clone of the node for the requested hash.
    fn get(&self, hash: &Hash256) -> Option<ForkTreeNode>;

    /// Return direct child hashes for the requested node.
    fn children(&self, hash: &Hash256) -> Vec<Hash256>;

    /// Return true if `ancestor` is an ancestor of `descendant`.
    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> bool;

    /// Find the common ancestor between two nodes.
    fn find_common_ancestor(&self, a: &Hash256, b: &Hash256) -> Option<Hash256>;

    /// Return the path from the node to the root.
    fn path_to_root(&self, hash: &Hash256) -> Vec<Hash256>;

    /// Return the current tip hashes.
    fn tips(&self) -> Vec<Hash256>;

    /// Return the active chain ending at the given tip.
    fn active_chain(&self, tip: &Hash256) -> Vec<Hash256>;

    /// Return the side chain for the given tip relative to an active tip.
    fn side_chain(&self, tip: &Hash256, active_tip: &Hash256) -> Vec<Hash256>;
}

/// A node in the fork tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForkTreeNode {
    /// Unique block hash.
    pub hash: Hash256,
    /// Parent block hash.
    pub parent_hash: Hash256,
    /// Block height.
    pub height: BlockHeight,
    /// Cumulative work for the branch.
    pub total_work: u128,
    /// Direct child hashes.
    pub children: HashSet<Hash256>,
}

impl ForkTreeNode {
    /// Create a new fork tree node.
    pub fn new(hash: Hash256, parent_hash: Hash256, height: BlockHeight, total_work: u128) -> Self {
        Self {
            hash,
            parent_hash,
            height,
            total_work,
            children: HashSet::new(),
        }
    }
}

/// A fork-aware tree of block hashes.
pub struct ForkTree {
    nodes: HashMap<Hash256, ForkTreeNode>,
    tips: HashSet<Hash256>,
}

impl ForkTree {
    /// Create a new empty fork tree.
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            tips: HashSet::new(),
        }
    }

    /// Insert a new node into the tree.
    pub fn insert(
        &mut self,
        hash: Hash256,
        parent_hash: Hash256,
        height: BlockHeight,
        total_work: u128,
    ) -> Result<()> {
        if self.nodes.contains_key(&hash) {
            return Err(ZetaError::ValidationError("duplicate block hash".into()));
        }

        if hash == parent_hash && height.as_u64() != 0 {
            return Err(ZetaError::ValidationError(
                "block parent hash equals block hash".into(),
            ));
        }

        let mut current = parent_hash;
        while let Some(parent) = self.nodes.get(&current) {
            if parent.hash == hash {
                return Err(ZetaError::ValidationError("fork cycle detected".into()));
            }
            if parent.height.as_u64() == 0 {
                break;
            }
            current = parent.parent_hash;
        }

        let node = ForkTreeNode::new(hash, parent_hash, height, total_work);
        self.nodes.insert(hash, node);

        if hash != parent_hash {
            if let Some(parent) = self.nodes.get_mut(&parent_hash) {
                parent.children.insert(hash);
                self.tips.remove(&parent_hash);
            }
        }

        self.tips.insert(hash);
        Ok(())
    }

    /// Remove a node from the tree.
    pub fn remove(&mut self, hash: &Hash256) -> Result<()> {
        let node = self.nodes.remove(hash).ok_or_else(|| {
            ZetaError::ValidationError("block hash not found in fork tree".into())
        })?;

        if let Some(parent) = self.nodes.get_mut(&node.parent_hash) {
            parent.children.remove(hash);
            if parent.children.is_empty() {
                self.tips.insert(parent.hash);
            }
        }

        self.tips.remove(hash);
        for child_hash in node.children {
            self.tips.insert(child_hash);
        }

        Ok(())
    }

    /// Return a node by hash.
    pub fn get(&self, hash: &Hash256) -> Option<&ForkTreeNode> {
        self.nodes.get(hash)
    }

    /// Return direct children of a node.
    pub fn children(&self, hash: &Hash256) -> Vec<Hash256> {
        self.get(hash)
            .map(|node| node.children.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Return true if `ancestor` is an ancestor of `descendant`.
    pub fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> bool {
        let mut current = *descendant;
        while let Some(node) = self.get(&current) {
            if node.hash == *ancestor {
                return true;
            }
            if node.height.as_u64() == 0 {
                break;
            }
            current = node.parent_hash;
        }
        false
    }

    /// Find the common ancestor between two nodes.
    pub fn find_common_ancestor(&self, a: &Hash256, b: &Hash256) -> Option<Hash256> {
        let mut ancestors = HashSet::new();
        let mut current_hash = *a;

        while let Some(node) = self.get(&current_hash) {
            ancestors.insert(current_hash);
            if node.height.as_u64() == 0 {
                break;
            }
            current_hash = node.parent_hash;
        }

        let mut current_hash = *b;
        while let Some(node) = self.get(&current_hash) {
            if ancestors.contains(&current_hash) {
                return Some(current_hash);
            }
            if node.height.as_u64() == 0 {
                break;
            }
            current_hash = node.parent_hash;
        }

        None
    }

    /// Return the path from a node to the root, inclusive.
    pub fn path_to_root(&self, hash: &Hash256) -> Vec<Hash256> {
        let mut path = Vec::new();
        let mut current = *hash;
        while let Some(node) = self.get(&current) {
            path.push(current);
            if node.height.as_u64() == 0 {
                break;
            }
            current = node.parent_hash;
        }
        path
    }

    /// Return the current tip hashes.
    pub fn tips(&self) -> Vec<Hash256> {
        self.tips.iter().copied().collect()
    }

    /// Return the active chain ending at the given tip.
    pub fn active_chain(&self, tip: &Hash256) -> Vec<Hash256> {
        self.path_to_root(tip)
    }

    /// Return the side chain for the given tip relative to an active tip.
    pub fn side_chain(&self, tip: &Hash256, active_tip: &Hash256) -> Vec<Hash256> {
        if tip == active_tip {
            return Vec::new();
        }

        let common = self.find_common_ancestor(tip, active_tip);
        let mut path = Vec::new();
        let mut current = *tip;

        while let Some(node) = self.get(&current) {
            if Some(current) == common {
                break;
            }
            path.push(current);
            if node.height.as_u64() == 0 {
                break;
            }
            current = node.parent_hash;
        }

        path
    }
}

impl ForkTreeTrait for ForkTree {
    fn get(&self, hash: &Hash256) -> Option<ForkTreeNode> {
        ForkTree::get(self, hash).cloned()
    }

    fn children(&self, hash: &Hash256) -> Vec<Hash256> {
        ForkTree::children(self, hash)
    }

    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> bool {
        ForkTree::is_ancestor(self, ancestor, descendant)
    }

    fn find_common_ancestor(&self, a: &Hash256, b: &Hash256) -> Option<Hash256> {
        ForkTree::find_common_ancestor(self, a, b)
    }

    fn path_to_root(&self, hash: &Hash256) -> Vec<Hash256> {
        ForkTree::path_to_root(self, hash)
    }

    fn tips(&self) -> Vec<Hash256> {
        ForkTree::tips(self)
    }

    fn active_chain(&self, tip: &Hash256) -> Vec<Hash256> {
        ForkTree::active_chain(self, tip)
    }

    fn side_chain(&self, tip: &Hash256, active_tip: &Hash256) -> Vec<Hash256> {
        ForkTree::side_chain(self, tip, active_tip)
    }
}

impl Default for ForkTree {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for ForkTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForkTree")
            .field("nodes", &self.nodes.keys().collect::<Vec<_>>())
            .field("tips", &self.tips)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    fn sample_hash(value: u8) -> Hash256 {
        Hash256::from([value; 32])
    }

    #[test]
    fn insert_and_get_node() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        assert!(tree.get(&genesis).is_some());
        assert!(tree.tips().contains(&genesis));
    }

    #[test]
    fn duplicate_insert_is_rejected() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        assert!(tree
            .insert(genesis, genesis, BlockHeight::new(0), 1)
            .is_err());
    }

    #[test]
    fn find_common_ancestor_for_forks() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        let a1 = sample_hash(1);
        let b1 = sample_hash(2);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        tree.insert(a1, genesis, BlockHeight::new(1), 2).unwrap();
        tree.insert(b1, genesis, BlockHeight::new(1), 2).unwrap();

        let ancestor = tree.find_common_ancestor(&a1, &b1).unwrap();
        assert_eq!(ancestor, genesis);
    }

    #[test]
    fn path_to_root_returns_height_ordered_chain() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        let child = sample_hash(1);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        tree.insert(child, genesis, BlockHeight::new(1), 2).unwrap();

        let path = tree.path_to_root(&child);
        assert_eq!(path, vec![child, genesis]);
    }

    #[test]
    fn side_chain_returns_branch_path() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        let a1 = sample_hash(1);
        let a2 = sample_hash(3);
        let b1 = sample_hash(2);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        tree.insert(a1, genesis, BlockHeight::new(1), 2).unwrap();
        tree.insert(a2, a1, BlockHeight::new(2), 3).unwrap();
        tree.insert(b1, genesis, BlockHeight::new(1), 2).unwrap();

        let side = tree.side_chain(&b1, &a2);
        assert_eq!(side, vec![b1]);
    }

    #[test]
    fn remove_node_updates_tips() {
        let mut tree = ForkTree::new();
        let genesis = sample_hash(0);
        let child = sample_hash(1);
        tree.insert(genesis, genesis, BlockHeight::new(0), 1)
            .unwrap();
        tree.insert(child, genesis, BlockHeight::new(1), 2).unwrap();
        tree.remove(&child).unwrap();
        assert!(tree.tips().contains(&genesis));
        assert!(!tree.tips().contains(&child));
    }
}
