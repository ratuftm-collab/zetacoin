//! Read-only blockchain view for ZetaCoin.
//!
//! The ChainView module provides a single read-only interface over the
//! blockchain state. It is intentionally isolated from execution, consensus,
//! wallet, and networking logic. ChainManager and other services should rely on
//! this trait-based read layer for all chain queries.
//!
//! The implementation is backend-agnostic and depends only on the stable
//! `BlockIndex`, `ForkTreeTrait`, and `ChainStateStorage` abstractions.

use std::error::Error;
use std::fmt;
use std::result::Result as StdResult;
use std::sync::Arc;

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::ZetaError;

type ChainViewResult<T> = StdResult<T, ChainViewError>;

use crate::block::Block;
use crate::chainstate::{ChainState, ChainStateStorage};
use crate::fork_tree::ForkTreeTrait;
use crate::header::BlockHeader;
use crate::index::{BlockIndex, BlockIndexEntryHandle, BlockStatus};

/// Errors returned by ChainView operations.
#[derive(Debug)]
pub enum ChainViewError {
    /// The requested block hash is not present in the index.
    BlockNotFound(Hash256),
    /// The best tip recorded in chain state is invalid or missing.
    InvalidBestTip(Hash256),
    /// The provided block hash is not part of the active chain.
    NotActive(Hash256),
    /// A requested ancestor relationship could not be resolved.
    InvalidAncestor(Hash256),
    /// A requested path cannot be built due to invalid chain structure.
    InvalidPath(String),
    /// Errors from underlying chain state or storage backends.
    Underlying(ZetaError),
}

impl fmt::Display for ChainViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChainViewError::BlockNotFound(hash) => {
                write!(f, "block not found: {}", hash.to_hex())
            }
            ChainViewError::InvalidBestTip(hash) => {
                write!(f, "invalid best tip: {}", hash.to_hex())
            }
            ChainViewError::NotActive(hash) => {
                write!(f, "block is not active: {}", hash.to_hex())
            }
            ChainViewError::InvalidAncestor(hash) => {
                write!(f, "invalid ancestor: {}", hash.to_hex())
            }
            ChainViewError::InvalidPath(message) => write!(f, "invalid path: {}", message),
            ChainViewError::Underlying(err) => write!(f, "chain view error: {}", err),
        }
    }
}

impl Error for ChainViewError {}

impl From<ZetaError> for ChainViewError {
    fn from(error: ZetaError) -> Self {
        ChainViewError::Underlying(error)
    }
}

/// Read-only blockchain query interface.
pub trait ChainView: Send + Sync {
    /// Return the best chain tip hash.
    fn best_tip(&self) -> ChainViewResult<Hash256>;

    /// Return the best chain height.
    fn best_height(&self) -> ChainViewResult<BlockHeight>;

    /// Return the total work of the best chain.
    fn best_work(&self) -> ChainViewResult<u128>;

    /// Return the genesis block for the current chain.
    fn genesis(&self) -> ChainViewResult<Arc<Block>>;

    /// Return the active chain blocks from genesis to tip.
    fn active_chain(&self) -> ChainViewResult<Vec<Arc<Block>>>;

    /// Return the active chain block hashes from genesis to tip.
    fn active_chain_hashes(&self) -> ChainViewResult<Vec<Hash256>>;

    /// Return the active chain block headers from genesis to tip.
    fn active_chain_headers(&self) -> ChainViewResult<Vec<BlockHeader>>;

    /// Return the active chain blocks from genesis to tip.
    fn active_chain_blocks(&self) -> ChainViewResult<Vec<Arc<Block>>>;

    /// Return the block for the given hash.
    fn block(&self, hash: &Hash256) -> ChainViewResult<Arc<Block>>;

    /// Return true if the block is known in the index.
    fn contains(&self, hash: &Hash256) -> bool;

    /// Return the chain height of the requested block.
    fn height(&self, hash: &Hash256) -> ChainViewResult<BlockHeight>;

    /// Return the cumulative chain work for the requested block.
    fn chain_work(&self, hash: &Hash256) -> ChainViewResult<u128>;

    /// Build a block locator starting from the given hash or from the active tip.
    fn locator(&self, start: Option<&Hash256>) -> ChainViewResult<Vec<Hash256>>;

    /// Return all tip hashes observed in the fork tree.
    fn tips(&self) -> Vec<Hash256>;

    /// Return side chains relative to the active tip.
    fn side_chains(&self) -> ChainViewResult<Vec<Vec<Hash256>>>;

    /// Return fork branches relative to the active tip.
    fn forks(&self) -> ChainViewResult<Vec<Vec<Hash256>>>;

    /// Return the common ancestor of two blocks.
    fn common_ancestor(&self, a: &Hash256, b: &Hash256) -> ChainViewResult<Hash256>;

    /// Return the ancestor of a block at the requested height.
    fn ancestor(&self, hash: &Hash256, height: BlockHeight) -> ChainViewResult<Hash256>;

    /// Return the path from the block to the genesis block.
    fn path_to_root(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>>;

    /// Return the ascending path between an ancestor and a descendant.
    fn path_between(
        &self,
        ancestor: &Hash256,
        descendant: &Hash256,
    ) -> ChainViewResult<Vec<Hash256>>;

    /// Return true if the block is on the active chain.
    fn is_active(&self, hash: &Hash256) -> ChainViewResult<bool>;

    /// Return true if `ancestor` is an ancestor of `descendant`.
    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> ChainViewResult<bool>;

    /// Return true if `descendant` is a descendant of `ancestor`.
    fn is_descendant(&self, descendant: &Hash256, ancestor: &Hash256) -> ChainViewResult<bool>;

    /// Return the branch from genesis to the requested block.
    fn branch(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>>;

    /// Return the longest chain recognized by the current view.
    fn longest_chain(&self) -> ChainViewResult<Vec<Hash256>>;

    /// Return the total number of blocks indexed.
    fn total_blocks(&self) -> usize;

    /// Return the status of the requested block.
    fn block_status(&self, hash: &Hash256) -> ChainViewResult<BlockStatus>;

    /// Return the direct children of the requested block.
    fn block_children(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>>;

    /// Return the parent hash of the requested block.
    fn block_parent(&self, hash: &Hash256) -> ChainViewResult<Hash256>;

    /// Return the depth of a block relative to the active tip.
    fn block_depth(&self, hash: &Hash256) -> ChainViewResult<u64>;

    /// Return the active chain confirmations for a block.
    fn block_confirmations(&self, hash: &Hash256) -> ChainViewResult<u64>;
}

/// Default read-only chain view implementation.
pub struct DefaultChainView {
    block_index: Arc<dyn BlockIndex>,
    fork_tree: Arc<dyn ForkTreeTrait>,
    chain_state_storage: Arc<dyn ChainStateStorage>,
}

impl DefaultChainView {
    /// Create a new ChainView from the provided dependencies.
    pub fn new(
        block_index: Arc<dyn BlockIndex>,
        fork_tree: Arc<dyn ForkTreeTrait>,
        chain_state_storage: Arc<dyn ChainStateStorage>,
    ) -> Self {
        Self {
            block_index,
            fork_tree,
            chain_state_storage,
        }
    }

    fn load_chain_state(&self) -> ChainViewResult<ChainState> {
        self.chain_state_storage
            .load()
            .map_err(ChainViewError::from)
    }

    fn block_entry(&self, hash: &Hash256) -> ChainViewResult<BlockIndexEntryHandle> {
        self.block_index
            .get(hash)
            .ok_or(ChainViewError::BlockNotFound(*hash))
    }

    fn active_tip(&self) -> ChainViewResult<Hash256> {
        let state = self.load_chain_state()?;
        if !self.block_index.contains(&state.best_hash) {
            return Err(ChainViewError::InvalidBestTip(state.best_hash));
        }
        Ok(state.best_hash)
    }

    fn get_block(&self, hash: &Hash256) -> ChainViewResult<Arc<Block>> {
        let entry = self.block_entry(hash)?;
        let guard = entry.read().map_err(|e| {
            ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
        })?;
        Ok(guard.block.clone())
    }

    fn get_children_hashes(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>> {
        let entry = self.block_entry(hash)?;
        let guard = entry.read().map_err(|e| {
            ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
        })?;
        Ok(guard.children.clone())
    }

    fn active_chain_hashes_internal(&self) -> ChainViewResult<Vec<Hash256>> {
        let tip = self.active_tip()?;
        self.branch(&tip)
    }

    fn build_locator(&self, start: &Hash256) -> ChainViewResult<Vec<Hash256>> {
        let path = self.path_to_root(start)?;
        if path.is_empty() {
            return Ok(Vec::new());
        }

        let mut locator = Vec::new();
        let mut step = 1usize;
        let mut index = 0usize;
        while index < path.len() {
            locator.push(path[index]);
            if path.len() - index <= 10 {
                index += 1;
            } else {
                index += step;
                step *= 2;
            }
        }

        Ok(locator)
    }
}

impl ChainViewBuilder {
    /// Create a new empty builder.
    pub fn new() -> Self {
        Self {
            block_index: None,
            fork_tree: None,
            chain_state_storage: None,
        }
    }

    /// Configure the block index dependency.
    pub fn with_block_index(mut self, block_index: Arc<dyn BlockIndex>) -> Self {
        self.block_index = Some(block_index);
        self
    }

    /// Configure the fork tree dependency.
    pub fn with_fork_tree(mut self, fork_tree: Arc<dyn ForkTreeTrait>) -> Self {
        self.fork_tree = Some(fork_tree);
        self
    }

    /// Configure the chain state storage dependency.
    pub fn with_chain_state_storage(
        mut self,
        chain_state_storage: Arc<dyn ChainStateStorage>,
    ) -> Self {
        self.chain_state_storage = Some(chain_state_storage);
        self
    }

    /// Build the default chain view.
    pub fn build(self) -> ChainViewResult<DefaultChainView> {
        let block_index = self
            .block_index
            .ok_or_else(|| ChainViewError::InvalidPath("missing block index".into()))?;
        let fork_tree = self
            .fork_tree
            .ok_or_else(|| ChainViewError::InvalidPath("missing fork tree".into()))?;
        let chain_state_storage = self
            .chain_state_storage
            .ok_or_else(|| ChainViewError::InvalidPath("missing chain state storage".into()))?;

        Ok(DefaultChainView::new(
            block_index,
            fork_tree,
            chain_state_storage,
        ))
    }
}

/// Builder for the chain view read layer.
pub struct ChainViewBuilder {
    block_index: Option<Arc<dyn BlockIndex>>,
    fork_tree: Option<Arc<dyn ForkTreeTrait>>,
    chain_state_storage: Option<Arc<dyn ChainStateStorage>>,
}

impl Default for ChainViewBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChainView for DefaultChainView {
    fn best_tip(&self) -> ChainViewResult<Hash256> {
        self.active_tip()
    }

    fn best_height(&self) -> ChainViewResult<BlockHeight> {
        Ok(self.load_chain_state()?.best_height)
    }

    fn best_work(&self) -> ChainViewResult<u128> {
        Ok(self.load_chain_state()?.total_work)
    }

    fn genesis(&self) -> ChainViewResult<Arc<Block>> {
        let state = self.load_chain_state()?;
        self.get_block(&state.genesis_hash)
    }

    fn active_chain(&self) -> ChainViewResult<Vec<Arc<Block>>> {
        self.active_chain_blocks()
    }

    fn active_chain_hashes(&self) -> ChainViewResult<Vec<Hash256>> {
        self.active_chain_hashes_internal()
    }

    fn active_chain_headers(&self) -> ChainViewResult<Vec<BlockHeader>> {
        self.active_chain_blocks().map(|blocks| {
            blocks
                .into_iter()
                .map(|block| block.header.clone())
                .collect()
        })
    }

    fn active_chain_blocks(&self) -> ChainViewResult<Vec<Arc<Block>>> {
        let hashes = self.active_chain_hashes_internal()?;
        hashes
            .into_iter()
            .map(|hash| self.get_block(&hash))
            .collect()
    }

    fn block(&self, hash: &Hash256) -> ChainViewResult<Arc<Block>> {
        self.get_block(hash)
    }

    fn contains(&self, hash: &Hash256) -> bool {
        self.block_index.contains(hash)
    }

    fn height(&self, hash: &Hash256) -> ChainViewResult<BlockHeight> {
        self.block_index
            .height(hash)
            .ok_or(ChainViewError::BlockNotFound(*hash))
    }

    fn chain_work(&self, hash: &Hash256) -> ChainViewResult<u128> {
        self.block_index
            .chain_work(hash)
            .ok_or(ChainViewError::BlockNotFound(*hash))
    }

    fn locator(&self, start: Option<&Hash256>) -> ChainViewResult<Vec<Hash256>> {
        let start_hash = match start {
            Some(hash) => *hash,
            None => self.active_tip()?,
        };
        if !self.contains(&start_hash) {
            return Err(ChainViewError::BlockNotFound(start_hash));
        }
        self.build_locator(&start_hash)
    }

    fn tips(&self) -> Vec<Hash256> {
        self.fork_tree.tips()
    }

    fn side_chains(&self) -> ChainViewResult<Vec<Vec<Hash256>>> {
        let active_tip = self.active_tip()?;
        let mut sides = Vec::new();
        for tip in self
            .fork_tree
            .tips()
            .into_iter()
            .filter(|hash| *hash != active_tip)
        {
            let chain = self.fork_tree.side_chain(&tip, &active_tip);
            if !chain.is_empty() {
                let mut reversed = chain;
                reversed.reverse();
                sides.push(reversed);
            }
        }
        Ok(sides)
    }

    fn forks(&self) -> ChainViewResult<Vec<Vec<Hash256>>> {
        self.side_chains()
    }

    fn common_ancestor(&self, a: &Hash256, b: &Hash256) -> ChainViewResult<Hash256> {
        self.block_index
            .find_common_ancestor(a, b)
            .map(|entry| {
                entry
                    .read()
                    .map_err(|e| {
                        ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
                    })
                    .map(|entry| entry.hash)
            })
            .transpose()?
            .ok_or_else(|| ChainViewError::InvalidPath("common ancestor not found".into()))
    }

    fn ancestor(&self, hash: &Hash256, height: BlockHeight) -> ChainViewResult<Hash256> {
        let path = self.path_to_root(hash)?;
        for entry_hash in path {
            let entry = self.block_entry(&entry_hash)?;
            let guard = entry.read().map_err(|e| {
                ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
            })?;
            if guard.height == height {
                return Ok(entry_hash);
            }
        }
        Err(ChainViewError::InvalidAncestor(*hash))
    }

    fn path_to_root(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>> {
        let path = self.block_index.path_to_root(hash);
        if path.is_empty() && !self.contains(hash) {
            return Err(ChainViewError::BlockNotFound(*hash));
        }
        if path.is_empty() {
            return Err(ChainViewError::InvalidPath(format!(
                "broken chain for {}",
                hash.to_hex()
            )));
        }
        Ok(path)
    }

    fn path_between(
        &self,
        ancestor: &Hash256,
        descendant: &Hash256,
    ) -> ChainViewResult<Vec<Hash256>> {
        let path = self.path_to_root(descendant)?;
        let index = path
            .iter()
            .position(|hash| hash == ancestor)
            .ok_or_else(|| {
                ChainViewError::InvalidPath(format!(
                    "{} is not an ancestor of {}",
                    ancestor.to_hex(),
                    descendant.to_hex()
                ))
            })?;
        let mut slice = path[..=index].to_vec();
        slice.reverse();
        Ok(slice)
    }

    fn is_active(&self, hash: &Hash256) -> ChainViewResult<bool> {
        let chain = self.active_chain_hashes()?;
        Ok(chain.contains(hash))
    }

    fn is_ancestor(&self, ancestor: &Hash256, descendant: &Hash256) -> ChainViewResult<bool> {
        if !self.contains(ancestor) {
            return Err(ChainViewError::BlockNotFound(*ancestor));
        }
        if !self.contains(descendant) {
            return Err(ChainViewError::BlockNotFound(*descendant));
        }
        Ok(self.block_index.is_ancestor(ancestor, descendant))
    }

    fn is_descendant(&self, descendant: &Hash256, ancestor: &Hash256) -> ChainViewResult<bool> {
        self.is_ancestor(ancestor, descendant)
    }

    fn branch(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>> {
        let mut path = self.path_to_root(hash)?;
        path.reverse();
        Ok(path)
    }

    fn longest_chain(&self) -> ChainViewResult<Vec<Hash256>> {
        self.branch(&self.active_tip()?)
    }

    fn total_blocks(&self) -> usize {
        self.block_index.count()
    }

    fn block_status(&self, hash: &Hash256) -> ChainViewResult<BlockStatus> {
        let entry = self.block_entry(hash)?;
        let guard = entry.read().map_err(|e| {
            ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
        })?;
        Ok(guard.status)
    }

    fn block_children(&self, hash: &Hash256) -> ChainViewResult<Vec<Hash256>> {
        self.get_children_hashes(hash)
    }

    fn block_parent(&self, hash: &Hash256) -> ChainViewResult<Hash256> {
        let entry = self.block_entry(hash)?;
        let guard = entry.read().map_err(|e| {
            ChainViewError::InvalidPath(format!("block index lock poisoned: {}", e))
        })?;
        if !self.contains(&guard.parent_hash) {
            return Err(ChainViewError::BlockNotFound(guard.parent_hash));
        }
        Ok(guard.parent_hash)
    }

    fn block_depth(&self, hash: &Hash256) -> ChainViewResult<u64> {
        let active_height = self.best_height()?.as_u64();
        let height = self.height(hash)?.as_u64();
        if height > active_height {
            return Err(ChainViewError::InvalidPath(format!(
                "block height {} is greater than active height {}",
                height, active_height
            )));
        }
        Ok(active_height - height)
    }

    fn block_confirmations(&self, hash: &Hash256) -> ChainViewResult<u64> {
        Ok(self.block_depth(hash)? + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Block;
    use crate::chainstate::ChainState;
    use crate::chainstate::MemoryChainStateStorage;
    use crate::fork_tree::ForkTree;
    use crate::header::BlockHeader;
    use crate::index::MemoryBlockIndex;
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

    fn sample_chain_state(best_hash: Hash256, genesis_hash: Hash256) -> ChainState {
        ChainState::new(
            Network::Devnet,
            BlockHeight::new(0),
            best_hash,
            1,
            1,
            Timestamp::from_secs(1_600_000_000),
            genesis_hash,
        )
        .unwrap()
    }

    #[test]
    fn builder_constructs_chain_view() {
        let index = Arc::new(MemoryBlockIndex::new());
        let fork_tree = Arc::new(ForkTree::new());
        let state = sample_chain_state(Hash256::from([1u8; 32]), Hash256::from([2u8; 32]));
        let storage = Arc::new(MemoryChainStateStorage::new(state).unwrap());

        let view = ChainViewBuilder::new()
            .with_block_index(index)
            .with_fork_tree(fork_tree)
            .with_chain_state_storage(storage)
            .build()
            .unwrap();

        assert_eq!(view.total_blocks(), 0);
    }

    #[test]
    fn best_tip_and_height_return_chain_state_values() {
        let genesis = sample_block(0, Hash256::from([0u8; 32]));
        let index = Arc::new(MemoryBlockIndex::new());
        index.insert(genesis.clone(), 1).unwrap();
        let mut fork_tree = ForkTree::new();
        fork_tree
            .insert(
                genesis.block_hash(),
                genesis.block_hash(),
                BlockHeight::new(0),
                1,
            )
            .unwrap();
        let fork_tree = Arc::new(fork_tree);
        let state = ChainState::new(
            Network::Devnet,
            BlockHeight::new(0),
            genesis.block_hash(),
            1,
            1,
            genesis.header.timestamp,
            genesis.block_hash(),
        )
        .unwrap();
        let storage = Arc::new(MemoryChainStateStorage::new(state).unwrap());
        let view = ChainViewBuilder::new()
            .with_block_index(index)
            .with_fork_tree(fork_tree)
            .with_chain_state_storage(storage)
            .build()
            .unwrap();

        assert_eq!(view.best_tip().unwrap(), genesis.block_hash());
        assert_eq!(view.best_height().unwrap(), BlockHeight::new(0));
    }
}
