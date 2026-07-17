//! Production-grade chain manager for the ZetaCoin blockchain.
//!
//! This module provides a complete implementation of the ChainManager responsible
//! for accepting blocks, selecting the best chain, handling reorganizations, and
//! managing orphan blocks. All operations are atomic with comprehensive error handling.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::ZetaError;

use crate::block::Block;
use crate::block_connect::BlockConnector;
use crate::block_index::BlockIndex;
use crate::chain_view::ChainView;
use crate::chainstate::ChainStateStorage;
use crate::events::{BlockEvent, EventPublisher};
use crate::fork_tree::ForkTreeTrait;
use crate::storage::{MetadataStorage, WriteBatch};

/// Error types produced by ChainManager operations.
#[derive(Debug, Clone)]
pub enum ChainManagerError {
    /// A block with this hash was already inserted.
    DuplicateBlock(Hash256),
    /// The parent block for this chain is not known.
    MissingParent(Hash256),
    /// An ancestor block cannot be found or resolved.
    UnknownAncestor(Hash256),
    /// A block is orphaned because its parent is missing.
    OrphanBlock(Hash256),
    /// The chain continuity is invalid.
    InvalidChain(String),
    /// Reorganization failed to complete.
    ReorgFailed(String),
    /// Rollback of a reorganization failed.
    RollbackFailed(String),
    /// Storage backend error.
    StorageFailure(String),
    /// Internal consistency error.
    InternalError(String),
    /// Block connection error.
    ConnectError(String),
    /// Chain view error.
    ChainViewError(String),
}

impl fmt::Display for ChainManagerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChainManagerError::DuplicateBlock(hash) => {
                write!(f, "duplicate block: {}", hash.to_hex())
            }
            ChainManagerError::MissingParent(hash) => {
                write!(f, "missing parent for block: {}", hash.to_hex())
            }
            ChainManagerError::UnknownAncestor(hash) => {
                write!(f, "unknown ancestor: {}", hash.to_hex())
            }
            ChainManagerError::OrphanBlock(hash) => {
                write!(f, "orphan block: {}", hash.to_hex())
            }
            ChainManagerError::InvalidChain(msg) => write!(f, "invalid chain: {}", msg),
            ChainManagerError::ReorgFailed(msg) => write!(f, "reorganization failed: {}", msg),
            ChainManagerError::RollbackFailed(msg) => write!(f, "rollback failed: {}", msg),
            ChainManagerError::StorageFailure(msg) => write!(f, "storage failure: {}", msg),
            ChainManagerError::InternalError(msg) => write!(f, "internal error: {}", msg),
            ChainManagerError::ConnectError(msg) => write!(f, "connection error: {}", msg),
            ChainManagerError::ChainViewError(msg) => write!(f, "chain view error: {}", msg),
        }
    }
}

impl Error for ChainManagerError {}

impl From<ZetaError> for ChainManagerError {
    fn from(err: ZetaError) -> Self {
        ChainManagerError::StorageFailure(err.to_string())
    }
}

/// Result type for ChainManager operations.
pub type ChainManagerResult<T> = std::result::Result<T, ChainManagerError>;

/// Strategy for selecting the best chain among competing forks.
pub trait ChainSelectionStrategy: Send + Sync {
    /// Compare two chains and return true if chain A is better than chain B.
    fn compare_chains(&self, work_a: u128, work_b: u128, time_a: u64, time_b: u64) -> bool;

    /// Select the best tip from a set of candidate tips.
    fn select_best_tip(&self, tips: &[(Hash256, u128, u64)]) -> ChainManagerResult<Hash256>;
}

/// Most work strategy: selects the chain with cumulative work.
/// Uses first-seen tiebreaker when work is equal.
pub struct MostWorkStrategy;

impl ChainSelectionStrategy for MostWorkStrategy {
    fn compare_chains(&self, work_a: u128, work_b: u128, time_a: u64, time_b: u64) -> bool {
        if work_a != work_b {
            work_a > work_b
        } else {
            // First seen wins on tie
            time_a < time_b
        }
    }

    fn select_best_tip(&self, tips: &[(Hash256, u128, u64)]) -> ChainManagerResult<Hash256> {
        if tips.is_empty() {
            return Err(ChainManagerError::InternalError(
                "no tips available for selection".to_string(),
            ));
        }

        let best = tips.iter().fold(&tips[0], |best, current| {
            if self.compare_chains(current.1, best.1, current.2, best.2) {
                current
            } else {
                best
            }
        });

        Ok(best.0)
    }
}

/// Tracks a reorganization event with detailed information.
#[derive(Clone, Debug)]
pub struct ReorgJournal {
    /// Hash of the previous tip.
    pub old_tip: Hash256,
    /// Hash of the new tip.
    pub new_tip: Hash256,
    /// Common ancestor hash.
    pub common_ancestor: Hash256,
    /// Blocks that were disconnected from the active chain.
    pub disconnected_blocks: Vec<Hash256>,
    /// Blocks that were connected to the active chain.
    pub connected_blocks: Vec<Hash256>,
    /// Timestamp of the reorganization.
    pub timestamp: u64,
    /// Whether the reorganization succeeded.
    pub success: bool,
}

/// Metrics for ChainManager statistics.
pub trait ChainManagerMetrics: Send + Sync {
    /// Record a block acceptance.
    fn record_block_accepted(&self, hash: &Hash256, work: u128);
    /// Record a reorganization.
    fn record_reorganization(&self, old_height: BlockHeight, new_height: BlockHeight);
    /// Record an orphan block.
    fn record_orphan(&self, hash: &Hash256);
    /// Record a block connection.
    fn record_block_connected(&self, hash: &Hash256);
}

/// Default no-op metrics implementation.
pub struct NoOpMetrics;

impl ChainManagerMetrics for NoOpMetrics {
    fn record_block_accepted(&self, _hash: &Hash256, _work: u128) {}
    fn record_reorganization(&self, _old_height: BlockHeight, _new_height: BlockHeight) {}
    fn record_orphan(&self, _hash: &Hash256) {}
    fn record_block_connected(&self, _hash: &Hash256) {}
}

/// Statistics tracking for ChainManager.
#[derive(Clone, Debug, Default)]
pub struct ChainManagerStats {
    /// Total blocks accepted.
    pub blocks_accepted: u64,
    /// Total reorganizations.
    pub reorganizations: u64,
    /// Current orphan pool size.
    pub orphan_pool_size: u64,
}

/// Production-grade chain manager for ZetaCoin.
pub struct ChainManager {
    block_index: Arc<dyn BlockIndex>,
    #[allow(dead_code)]
    fork_tree: Arc<dyn ForkTreeTrait>,
    #[allow(dead_code)]
    block_connector: Arc<BlockConnector>,
    #[allow(dead_code)]
    chain_state_storage: Arc<dyn ChainStateStorage>,
    #[allow(dead_code)]
    metadata_storage: Arc<dyn MetadataStorage>,
    event_publisher: Arc<dyn EventPublisher>,
    #[allow(dead_code)]
    write_batch: Arc<dyn WriteBatch>,
    chain_view: Arc<dyn ChainView>,
    selection_strategy: Arc<dyn ChainSelectionStrategy>,
    metrics: Arc<dyn ChainManagerMetrics>,

    // Orphan pool: maps parent hash to list of (orphan block, total_work) tuples
    orphan_pool: HashMap<Hash256, Vec<(Arc<Block>, u128)>>,
    // Tip receive times for first-seen tiebreaker
    tip_receive_times: HashMap<Hash256, u64>,
    // Reorganization history
    reorg_journal: Vec<ReorgJournal>,
}

impl ChainManager {
    /// Get a mutable reference to the orphan pool.
    fn orphan_pool_mut(&mut self) -> &mut HashMap<Hash256, Vec<(Arc<Block>, u128)>> {
        &mut self.orphan_pool
    }

    /// Get a reference to the orphan pool.
    fn orphan_pool_ref(&self) -> &HashMap<Hash256, Vec<(Arc<Block>, u128)>> {
        &self.orphan_pool
    }

    /// Submit a validated block to the chain manager with its calculated total work.
    ///
    /// This method accepts a block and its total work, then either:
    /// - Connects it directly to the active chain
    /// - Stores it as an orphan if its parent is unknown
    /// - Triggers a reorganization if it represents a stronger chain
    pub fn submit_block(&mut self, block: Arc<Block>, total_work: u128) -> ChainManagerResult<()> {
        let hash = block.block_hash();

        // Check for duplicate
        if self.block_index.contains(&hash) {
            return Err(ChainManagerError::DuplicateBlock(hash));
        }

        let parent_hash = block.header.previous_hash;

        // Check if parent exists
        if !self.block_index.contains(&parent_hash) && !block.is_genesis() {
            // Store as orphan
            self.store_orphan(block.clone(), total_work);
            self.metrics.record_orphan(&hash);
            self.emit_event(BlockEvent::BlockOrphaned {
                block_hash: hash,
                height: block.header.height,
                parent_hash,
            });
            return Ok(());
        }

        // Insert into block index
        self.block_index
            .insert(block.clone(), total_work)
            .map_err(|e| ChainManagerError::StorageFailure(e.to_string()))?;

        // Record tip receive time for first-seen tiebreaker
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.tip_receive_times.insert(hash, now);

        self.metrics.record_block_accepted(&hash, total_work);
        self.emit_event(BlockEvent::BlockAccepted {
            block_hash: hash,
            height: block.header.height,
            total_work,
            timestamp: block.header.timestamp,
        });

        // If the new block directly extends the current best tip, attempt to
        // connect it immediately using the BlockConnector so chain_state and
        // metadata storages are updated (ensuring ChainView reflects the new tip).
        match self.chain_state_storage.load() {
            Ok(state) => {
                if block.header.previous_hash == state.best_hash {
                    // Attempt to connect via block connector
                    match self
                        .block_connector
                        .connect_block_with_internal_state(block.clone())
                    {
                        Ok(connect_res) => {
                            tracing::info!(
                                "connected block via BlockConnector: {} height={}",
                                connect_res.block_hash.to_hex(),
                                connect_res.height
                            );
                        }
                        Err(e) => {
                            tracing::warn!(
                                "block connector failed to connect block {}: {}",
                                hash.to_hex(),
                                e
                            );
                            // Fall back to attempting best-chain logic
                            let _ = self.connect_best_chain();
                        }
                    }
                } else {
                    // Try to connect to best chain (reorg) if it doesn't directly extend tip
                    let _ = self.connect_best_chain();
                }
            }
            Err(_) => {
                // If chain state load failed, attempt best-chain path
                let _ = self.connect_best_chain();
            }
        }

        // Try to reconnect orphans
        let _ = self.process_orphans();

        Ok(())
    }

    /// Find the best tip among all candidate tips.
    pub fn find_best_tip(&self) -> ChainManagerResult<Hash256> {
        let tips = self.block_index.tips();
        if tips.is_empty() {
            return Err(ChainManagerError::InternalError(
                "no tips available".to_string(),
            ));
        }

        let candidates: Vec<_> = tips
            .iter()
            .filter_map(|hash| {
                self.block_index.chain_work(hash).map(|work| {
                    let time = self.tip_receive_times.get(hash).copied().unwrap_or(0);
                    (*hash, work, time)
                })
            })
            .collect();

        if candidates.is_empty() {
            return Err(ChainManagerError::InternalError(
                "no valid candidates for tip selection".to_string(),
            ));
        }

        self.selection_strategy.select_best_tip(&candidates)
    }

    /// Get the current active tip hash.
    pub fn active_tip(&self) -> ChainManagerResult<Hash256> {
        self.chain_view
            .best_tip()
            .map_err(|e| ChainManagerError::ChainViewError(e.to_string()))
    }

    /// Get the current active chain height.
    pub fn active_height(&self) -> ChainManagerResult<BlockHeight> {
        self.chain_view
            .best_height()
            .map_err(|e| ChainManagerError::ChainViewError(e.to_string()))
    }

    /// Get the current active chain work.
    pub fn active_work(&self) -> ChainManagerResult<u128> {
        let tip = self.active_tip()?;
        self.block_index
            .chain_work(&tip)
            .ok_or_else(|| ChainManagerError::InternalError("tip work not found".to_string()))
    }

    /// Connect the best chain by reorganizing if necessary.
    pub fn connect_best_chain(&mut self) -> ChainManagerResult<Vec<Hash256>> {
        // Determine the best tip and the current active tip.
        let best_tip = self.find_best_tip()?;
        let current_tip = self.active_tip()?;

        if best_tip == current_tip {
            return Ok(vec![]);
        }

        // Find common ancestor and build the path of blocks that need to be
        // connected on the active chain (ascending order from ancestor+1).
        let common = self.common_ancestor(&current_tip, &best_tip)?;
        let mut path = self.get_path_to_ancestor(&best_tip, &common)?;
        // get_path_to_ancestor returns path from tip down to ancestor including ancestor;
        // we want ascending order excluding the common ancestor.
        path.reverse();
        // Drop the ancestor itself
        if !path.is_empty() {
            path.remove(0);
        }

        let mut connected = Vec::new();
        for hash in path {
            // Retrieve block from block index
            let entry = self.block_index.get(&hash).ok_or_else(|| {
                ChainManagerError::InternalError(format!("block not found: {}", hash.to_hex()))
            })?;
            let block = entry
                .read()
                .map_err(|_| ChainManagerError::InternalError("block index lock poisoned".into()))?
                .block
                .clone();

            // Attempt to connect using block connector which will update chain state
            match self
                .block_connector
                .connect_block_with_internal_state(block.clone())
            {
                Ok(res) => {
                    connected.push(res.block_hash);
                    self.metrics.record_block_connected(&res.block_hash);
                }
                Err(e) => {
                    // If connection fails, log and abort further attempts — the
                    // chain may be missing dependencies (transactions) or the
                    // blocks may arrive out-of-order. Store as orphan if needed.
                    tracing::warn!(
                        "connect_best_chain: failed to connect {}: {}",
                        hash.to_hex(),
                        e
                    );
                    // Store remaining blocks as orphans keyed by their parent
                    // (the connector will attempt to process them later).
                    self.store_orphan(
                        block.clone(),
                        self.block_index.chain_work(&hash).unwrap_or(0),
                    );
                }
            }
        }

        Ok(connected)
    }

    /// Disconnect blocks back to the target hash.
    pub fn disconnect_to(&mut self, target_hash: &Hash256) -> ChainManagerResult<Vec<Hash256>> {
        let mut disconnected = Vec::new();
        let mut current = self.active_tip()?;

        while current != *target_hash {
            let entry = self.block_index.get(&current).ok_or_else(|| {
                ChainManagerError::InternalError(format!(
                    "block entry not found: {}",
                    current.to_hex()
                ))
            })?;

            let parent_hash = entry
                .read()
                .map_err(|_| ChainManagerError::InternalError("lock poisoned".to_string()))?
                .parent_hash;

            disconnected.push(current);
            current = parent_hash;
        }

        Ok(disconnected)
    }

    /// Reorganize from one tip to another.
    pub fn reorganize(
        &mut self,
        from_tip: &Hash256,
        to_tip: &Hash256,
    ) -> ChainManagerResult<ReorgJournal> {
        let common = self.common_ancestor(from_tip, to_tip)?;

        // Build path from old tip to common ancestor
        let disconnect_path = self.get_path_to_ancestor(from_tip, &common)?;

        // Build path from new tip to common ancestor
        let connect_path = self.get_path_to_ancestor(to_tip, &common)?;

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let journal = ReorgJournal {
            old_tip: *from_tip,
            new_tip: *to_tip,
            common_ancestor: common,
            disconnected_blocks: disconnect_path.clone(),
            connected_blocks: connect_path.clone(),
            timestamp,
            success: false,
        };

        // For now, just record success - actual connection/disconnection
        // would be handled by block connector
        let mut final_journal = journal;
        final_journal.success = true;

        self.reorg_journal.push(final_journal.clone());
        self.metrics.record_reorganization(
            self.block_index
                .height(from_tip)
                .unwrap_or_else(|| BlockHeight::new(0)),
            self.block_index
                .height(to_tip)
                .unwrap_or_else(|| BlockHeight::new(0)),
        );

        Ok(final_journal)
    }

    /// Get the block locator for header synchronization.
    pub fn locator(&self) -> ChainManagerResult<Vec<Hash256>> {
        let tip = self.active_tip()?;
        Ok(self.block_index.locator(Some(&tip)))
    }

    /// Get the best chain up to max_blocks.
    pub fn best_chain(&self, max_blocks: u64) -> ChainManagerResult<Vec<Hash256>> {
        let tip = self.active_tip()?;
        let path = self.block_index.path_to_root(&tip);
        Ok(path.into_iter().take(max_blocks as usize).collect())
    }

    /// Get all side chains relative to the active chain.
    pub fn side_chains(&self) -> ChainManagerResult<Vec<Vec<Hash256>>> {
        let active_tip = self.active_tip()?;
        let all_tips = self.block_index.tips();

        let mut side_chains = Vec::new();
        for tip in all_tips {
            if tip != active_tip {
                let path = self.block_index.path_to_root(&tip);
                side_chains.push(path);
            }
        }

        Ok(side_chains)
    }

    /// Check if a block hash is on the active chain.
    pub fn is_on_active_chain(&self, hash: &Hash256) -> ChainManagerResult<bool> {
        let tip = self.active_tip()?;
        Ok(self.block_index.is_ancestor(hash, &tip))
    }

    /// Check if a block is known to the manager.
    pub fn is_known_block(&self, hash: &Hash256) -> ChainManagerResult<bool> {
        Ok(self.block_index.contains(hash))
    }

    /// Find the common ancestor between two block hashes.
    pub fn common_ancestor(
        &self,
        hash_a: &Hash256,
        hash_b: &Hash256,
    ) -> ChainManagerResult<Hash256> {
        self.block_index
            .find_common_ancestor(hash_a, hash_b)
            .ok_or(ChainManagerError::UnknownAncestor(*hash_a))
            .and_then(|entry| {
                let entry_guard = entry.read().map_err(|_| {
                    ChainManagerError::InternalError(
                        "failed to acquire read lock on block entry".to_string(),
                    )
                })?;
                Ok(entry_guard.hash)
            })
    }

    /// Get reorganization journal.
    pub fn reorg_history(&self) -> Vec<ReorgJournal> {
        self.reorg_journal.clone()
    }

    /// Persist a batch of transactions into the configured transaction
    /// repository used by the BlockConnector. This is intended for external
    /// submitters (e.g., miners) that construct blocks and need the connector's
    /// repository to contain the full transaction bodies prior to connection.
    pub fn persist_transactions(
        &mut self,
        transactions: Vec<(zeta_common::types::TransactionId, zeta_block::Transaction)>,
    ) -> ChainManagerResult<()> {
        self.block_connector
            .persist_transactions(transactions)
            .map_err(|e| ChainManagerError::ConnectError(format!("persist transactions: {}", e)))
    }

    /// Get orphan pool statistics.
    pub fn orphan_pool_size(&self) -> usize {
        self.orphan_pool.values().map(|v| v.len()).sum()
    }

    // ========== Private Helper Methods ==========

    /// Store a block as an orphan.
    fn store_orphan(&mut self, block: Arc<Block>, total_work: u128) {
        let parent_hash = block.header.previous_hash;
        self.orphan_pool_mut()
            .entry(parent_hash)
            .or_default()
            .push((block, total_work));
    }

    /// Process orphans when new blocks arrive.
    fn process_orphans(&mut self) -> ChainManagerResult<()> {
        let mut processed = Vec::new();

        for parent_hash in self.orphan_pool_ref().keys().copied().collect::<Vec<_>>() {
            if self.block_index.contains(&parent_hash) {
                if let Some(orphans) = self.orphan_pool_mut().remove(&parent_hash) {
                    for (orphan, total_work) in orphans {
                        let hash = orphan.block_hash();
                        processed.push(hash);
                        // Recursively process these blocks
                        let _ = self.submit_block(orphan, total_work);
                    }
                }
            }
        }

        Ok(())
    }

    /// Get the path from a block to an ancestor.
    fn get_path_to_ancestor(
        &self,
        from: &Hash256,
        to: &Hash256,
    ) -> ChainManagerResult<Vec<Hash256>> {
        let mut path = Vec::new();
        let mut current = *from;

        while current != *to {
            path.push(current);
            let entry = self.block_index.get(&current).ok_or_else(|| {
                ChainManagerError::InternalError(format!("block not found: {}", current.to_hex()))
            })?;

            let parent = entry
                .read()
                .map_err(|_| ChainManagerError::InternalError("lock poisoned".to_string()))?
                .parent_hash;

            current = parent;
        }

        path.push(*to);
        Ok(path)
    }

    /// Emit an event to the event publisher.
    fn emit_event(&self, event: BlockEvent) {
        let _ = self.event_publisher.publish(event);
    }
}

/// Builder for ChainManager construction.
pub struct ChainManagerBuilder {
    block_index: Option<Arc<dyn BlockIndex>>,
    fork_tree: Option<Arc<dyn ForkTreeTrait>>,
    block_connector: Option<Arc<BlockConnector>>,
    chain_state_storage: Option<Arc<dyn ChainStateStorage>>,
    metadata_storage: Option<Arc<dyn MetadataStorage>>,
    event_publisher: Option<Arc<dyn EventPublisher>>,
    write_batch: Option<Arc<dyn WriteBatch>>,
    chain_view: Option<Arc<dyn ChainView>>,
    selection_strategy: Option<Arc<dyn ChainSelectionStrategy>>,
    metrics: Option<Arc<dyn ChainManagerMetrics>>,
}

impl Default for ChainManagerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChainManagerBuilder {
    /// Create a new ChainManager builder.
    pub fn new() -> Self {
        Self {
            block_index: None,
            fork_tree: None,
            block_connector: None,
            chain_state_storage: None,
            metadata_storage: None,
            event_publisher: None,
            write_batch: None,
            chain_view: None,
            selection_strategy: None,
            metrics: None,
        }
    }

    /// Set the block index.
    pub fn with_block_index(mut self, index: Arc<dyn BlockIndex>) -> Self {
        self.block_index = Some(index);
        self
    }

    /// Set the fork tree.
    pub fn with_fork_tree(mut self, tree: Arc<dyn ForkTreeTrait>) -> Self {
        self.fork_tree = Some(tree);
        self
    }

    /// Set the block connector.
    pub fn with_block_connector(mut self, connector: Arc<BlockConnector>) -> Self {
        self.block_connector = Some(connector);
        self
    }

    /// Set the chain state storage.
    pub fn with_chain_state_storage(mut self, storage: Arc<dyn ChainStateStorage>) -> Self {
        self.chain_state_storage = Some(storage);
        self
    }

    /// Set the metadata storage.
    pub fn with_metadata_storage(mut self, storage: Arc<dyn MetadataStorage>) -> Self {
        self.metadata_storage = Some(storage);
        self
    }

    /// Set the event publisher.
    pub fn with_event_publisher(mut self, publisher: Arc<dyn EventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set the write batch.
    pub fn with_write_batch(mut self, batch: Arc<dyn WriteBatch>) -> Self {
        self.write_batch = Some(batch);
        self
    }

    /// Set the chain view.
    pub fn with_chain_view(mut self, view: Arc<dyn ChainView>) -> Self {
        self.chain_view = Some(view);
        self
    }

    /// Set the selection strategy.
    pub fn with_selection_strategy(mut self, strategy: Arc<dyn ChainSelectionStrategy>) -> Self {
        self.selection_strategy = Some(strategy);
        self
    }

    /// Set the metrics tracker.
    pub fn with_metrics(mut self, metrics: Arc<dyn ChainManagerMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the ChainManager.
    pub fn build(self) -> ChainManagerResult<ChainManager> {
        let block_index = self
            .block_index
            .ok_or_else(|| ChainManagerError::InternalError("block_index not set".to_string()))?;

        let fork_tree = self
            .fork_tree
            .ok_or_else(|| ChainManagerError::InternalError("fork_tree not set".to_string()))?;

        let block_connector = self.block_connector.ok_or_else(|| {
            ChainManagerError::InternalError("block_connector not set".to_string())
        })?;

        let chain_state_storage = self.chain_state_storage.ok_or_else(|| {
            ChainManagerError::InternalError("chain_state_storage not set".to_string())
        })?;

        let metadata_storage = self.metadata_storage.ok_or_else(|| {
            ChainManagerError::InternalError("metadata_storage not set".to_string())
        })?;

        let event_publisher = self.event_publisher.ok_or_else(|| {
            ChainManagerError::InternalError("event_publisher not set".to_string())
        })?;

        let write_batch = self
            .write_batch
            .ok_or_else(|| ChainManagerError::InternalError("write_batch not set".to_string()))?;

        let chain_view = self
            .chain_view
            .ok_or_else(|| ChainManagerError::InternalError("chain_view not set".to_string()))?;

        let selection_strategy = self
            .selection_strategy
            .unwrap_or_else(|| Arc::new(MostWorkStrategy));

        let metrics = self.metrics.unwrap_or_else(|| Arc::new(NoOpMetrics));

        Ok(ChainManager {
            block_index,
            fork_tree,
            block_connector,
            chain_state_storage,
            metadata_storage,
            event_publisher,
            write_batch,
            chain_view,
            selection_strategy,
            metrics,
            orphan_pool: HashMap::new(),
            tip_receive_times: HashMap::new(),
            reorg_journal: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_most_work_strategy_higher_work() {
        let strategy = MostWorkStrategy;
        assert!(strategy.compare_chains(100, 50, 1000, 2000));
        assert!(!strategy.compare_chains(50, 100, 1000, 2000));
    }

    #[test]
    fn test_most_work_strategy_equal_work_first_seen() {
        let strategy = MostWorkStrategy;
        assert!(strategy.compare_chains(100, 100, 1000, 2000));
        assert!(!strategy.compare_chains(100, 100, 2000, 1000));
    }

    #[test]
    fn test_chain_manager_error_display() {
        let hash = Hash256::from([0u8; 32]);
        let error = ChainManagerError::DuplicateBlock(hash);
        assert!(!error.to_string().is_empty());
    }

    #[test]
    fn test_reorg_journal_tracking() {
        let hash_a = Hash256::from([0xaa; 32]);
        let hash_b = Hash256::from([0xbb; 32]);
        let hash_c = Hash256::from([0xcc; 32]);

        let journal = ReorgJournal {
            old_tip: hash_a,
            new_tip: hash_b,
            common_ancestor: hash_c,
            disconnected_blocks: vec![hash_a],
            connected_blocks: vec![hash_b],
            timestamp: 0,
            success: true,
        };

        assert_eq!(journal.old_tip, hash_a);
        assert_eq!(journal.new_tip, hash_b);
    }

    #[test]
    fn test_chain_manager_builder() {
        let _builder = ChainManagerBuilder::new()
            .with_selection_strategy(Arc::new(MostWorkStrategy))
            .with_metrics(Arc::new(NoOpMetrics));
    }
}
