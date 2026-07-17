//! Fork management abstractions and default chain selection rules.
//!
//! This module detects competing branches, compares chain work, and identifies
//! common ancestors for reorganization.

use std::cmp::Ordering;
use std::sync::Arc;

use zeta_common::result::Result;
use zeta_common::ZetaError;

use crate::index::BlockIndex;
use crate::Block;

/// Fork manager abstraction used by the chain engine.
pub trait ForkManager: Send + Sync {
    /// Compare two total work values and return the chain selection ordering.
    fn compare_work(&self, candidate_work: u128, current_work: u128) -> Ordering;

    /// Return true if the candidate block extends the current best tip.
    fn is_direct_extension(&self, candidate: &Block, current_tip: &Block) -> bool;

    /// Find the common ancestor between a candidate tip and the current best tip.
    fn find_common_ancestor(
        &self,
        candidate: &Arc<Block>,
        current_tip: &Arc<Block>,
        index: &dyn BlockIndex,
    ) -> Result<Option<Arc<Block>>>;
}

/// Default fork manager implementation that selects the chain with greater total work.
pub struct DefaultForkManager;

impl DefaultForkManager {
    /// Create a new default fork manager.
    pub fn new() -> Self {
        Self {}
    }
}

impl Default for DefaultForkManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ForkManager for DefaultForkManager {
    fn compare_work(&self, candidate_work: u128, current_work: u128) -> Ordering {
        candidate_work.cmp(&current_work)
    }

    fn is_direct_extension(&self, candidate: &Block, current_tip: &Block) -> bool {
        candidate.header.previous_hash == current_tip.block_hash()
    }

    fn find_common_ancestor(
        &self,
        candidate: &Arc<Block>,
        current_tip: &Arc<Block>,
        index: &dyn BlockIndex,
    ) -> Result<Option<Arc<Block>>> {
        if candidate.block_hash() == current_tip.block_hash() {
            return Ok(Some(candidate.clone()));
        }

        let mut a = candidate.clone();
        let mut b = current_tip.clone();

        while a.header.height > b.header.height {
            a = index.get_parent(&a.block_hash()).ok_or_else(|| {
                ZetaError::ValidationError("missing parent while finding ancestor".into())
            })?;
        }

        while b.header.height > a.header.height {
            b = index.get_parent(&b.block_hash()).ok_or_else(|| {
                ZetaError::ValidationError("missing parent while finding ancestor".into())
            })?;
        }

        while a.block_hash() != b.block_hash() {
            a = index.get_parent(&a.block_hash()).ok_or_else(|| {
                ZetaError::ValidationError("missing parent while finding ancestor".into())
            })?;
            b = index.get_parent(&b.block_hash()).ok_or_else(|| {
                ZetaError::ValidationError("missing parent while finding ancestor".into())
            })?;
        }

        Ok(Some(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::BlockHeader;
    use crate::index::MemoryBlockIndex;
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
    fn find_common_ancestor_on_branch() {
        let index = MemoryBlockIndex::new();
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let child_a = sample_block(1, genesis.block_hash());
        let child_b = sample_block(2, child_a.block_hash());
        index.insert(genesis.clone(), 1).unwrap();
        index.insert(child_a.clone(), 2).unwrap();
        index.insert(child_b.clone(), 3).unwrap();

        let fork = DefaultForkManager::new();
        let ancestor = fork
            .find_common_ancestor(&child_b, &child_b, &index)
            .unwrap()
            .unwrap();
        assert_eq!(ancestor.block_hash(), child_b.block_hash());
    }
}
