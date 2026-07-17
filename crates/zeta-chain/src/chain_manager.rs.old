//! Chain manager and block import pipeline for the ZetaCoin blockchain.
//!
//! This module wires together validation, indexing, forks, orphan handling, and
//! chain state updates into a single engine that maintains the canonical chain.

use std::cmp::Ordering;
use std::collections::VecDeque;
use std::sync::Arc;

use zeta_common::hash::Hash256;
use zeta_common::result::Result;
use zeta_common::traits::Validate;
use zeta_common::ZetaError;

use crate::block::Block;
use crate::chainstate::ChainState;
use crate::chainstate::ChainStateStorage;
use crate::events::{BlockEvent, EventPublisher};
use crate::fork::ForkManager;
use crate::index::BlockIndex;
use crate::orphan::OrphanPool;
use crate::validator::BlockValidator;

/// The chain manager is responsible for accepting candidate blocks and
/// maintaining the active chain state.
pub trait ChainManager: Send + Sync {
    /// Import a block through the chain engine pipeline.
    fn submit_block(&mut self, block: Block) -> Result<Vec<BlockEvent>>;

    /// Return the currently active chain state.
    fn current_state(&self) -> ChainState;

    /// Retrieve a block by its hash, if known.
    fn get_block(&self, hash: &Hash256) -> Option<Arc<Block>>;
}

/// Import pipeline abstraction for the core chain engine.
pub trait BlockImportPipeline: Send + Sync {
    /// Import a block and return emitted events.
    fn import_block(&mut self, block: Block) -> Result<Vec<BlockEvent>>;
}

/// Default chain manager implementation.
pub struct DefaultChainManager {
    validator: Arc<dyn BlockValidator>,
    index: Arc<dyn BlockIndex>,
    orphan_pool: Arc<dyn OrphanPool>,
    fork_manager: Arc<dyn ForkManager>,
    event_publisher: Arc<dyn EventPublisher>,
    chain_state_storage: Arc<dyn ChainStateStorage>,
    chain_state: ChainState,
}

impl DefaultChainManager {
    /// Construct a new chain manager from the provided engine components and
    /// initial chain state.
    pub fn new(
        validator: Arc<dyn BlockValidator>,
        index: Arc<dyn BlockIndex>,
        orphan_pool: Arc<dyn OrphanPool>,
        fork_manager: Arc<dyn ForkManager>,
        event_publisher: Arc<dyn EventPublisher>,
        chain_state_storage: Arc<dyn ChainStateStorage>,
        genesis_block: Arc<Block>,
    ) -> Result<Self> {
        let chain_state = chain_state_storage.load()?;
        if chain_state.chain_id != genesis_block.header.chain_id {
            return Err(ZetaError::ValidationError(
                "chain state network does not match genesis block".into(),
            ));
        }
        if chain_state.genesis_hash != genesis_block.block_hash() {
            return Err(ZetaError::ValidationError(
                "chain state genesis hash does not match provided genesis block".into(),
            ));
        }

        let mut manager = Self {
            validator,
            index,
            orphan_pool,
            fork_manager,
            event_publisher,
            chain_state_storage,
            chain_state,
        };

        manager.register_genesis(genesis_block)?;
        Ok(manager)
    }

    fn register_genesis(&mut self, genesis_block: Arc<Block>) -> Result<()> {
        if !genesis_block.is_genesis() {
            return Err(ZetaError::ValidationError(
                "provided genesis block is not a valid genesis".into(),
            ));
        }

        let genesis_hash = genesis_block.block_hash();
        if self.index.contains(&genesis_hash) {
            return Ok(());
        }

        let work = self.validator.block_work(&genesis_block)?;
        self.index.insert(genesis_block, work)?;
        Ok(())
    }

    fn publish_event(&self, event: BlockEvent) -> Result<()> {
        self.event_publisher.publish(event)
    }

    fn save_chain_state(&self) -> Result<()> {
        self.chain_state.validate()?;
        self.chain_state_storage.save(&self.chain_state)
    }

    fn accept_block(&mut self, block: Arc<Block>, total_work: u128) -> Result<Vec<BlockEvent>> {
        self.index.insert(block.clone(), total_work)?;

        let current_tip = self
            .index
            .get_by_hash(&self.chain_state.best_hash)
            .ok_or_else(|| {
                ZetaError::InternalError("current best chain tip is missing from index".into())
            })?;

        let mut events = Vec::new();
        let block_hash = block.block_hash();
        let height = block.header.height;

        let direct_extension = self.fork_manager.is_direct_extension(&block, &current_tip);
        let current_work = self.chain_state.total_work;

        if direct_extension {
            self.chain_state.best_hash = block_hash;
            self.chain_state.best_height = height;
            self.chain_state.total_work = total_work;
            self.chain_state.difficulty = block.header.difficulty_target;
            self.chain_state.last_block_time = block.header.timestamp;
            self.save_chain_state()?;
            let event = BlockEvent::BlockAccepted {
                block_hash,
                height,
                total_work,
                timestamp: block.header.timestamp,
            };
            self.publish_event(event.clone())?;
            events.push(event);
        } else {
            let compare = self.fork_manager.compare_work(total_work, current_work);
            let fork_event = BlockEvent::ForkDetected {
                block_hash,
                height,
                parent_hash: block.header.previous_hash,
                total_work,
            };
            self.publish_event(fork_event.clone())?;
            events.push(fork_event);

            if compare == Ordering::Greater {
                let current_tip_hash = current_tip.block_hash();
                let common_ancestor = self
                    .fork_manager
                    .find_common_ancestor(&block, &current_tip, self.index.as_ref())?
                    .ok_or_else(|| {
                        ZetaError::InternalError(
                            "failed to find common ancestor during reorganization".into(),
                        )
                    })?;

                self.chain_state.best_hash = block_hash;
                self.chain_state.best_height = height;
                self.chain_state.total_work = total_work;
                self.chain_state.difficulty = block.header.difficulty_target;
                self.chain_state.last_block_time = block.header.timestamp;
                self.save_chain_state()?;

                let reorg_event = BlockEvent::ChainReorganized {
                    old_tip: current_tip_hash,
                    new_tip: block_hash,
                    common_ancestor: common_ancestor.block_hash(),
                    old_height: current_tip.header.height,
                    new_height: height,
                };
                self.publish_event(reorg_event.clone())?;
                events.push(reorg_event);
            } else {
                let accepted = BlockEvent::BlockAccepted {
                    block_hash,
                    height,
                    total_work,
                    timestamp: block.header.timestamp,
                };
                self.publish_event(accepted.clone())?;
                events.push(accepted);
            }
        }

        Ok(events)
    }

    fn process_orphans(
        &mut self,
        parent_hash: &Hash256,
        mut pending_events: Vec<BlockEvent>,
    ) -> Result<Vec<BlockEvent>> {
        let mut queue: VecDeque<Arc<Block>> = self.orphan_pool.take_children(parent_hash).into();

        while let Some(orphan_block) = queue.pop_front() {
            let hash = orphan_block.block_hash();
            let parent = self.index.get_by_hash(&orphan_block.header.previous_hash);
            match parent {
                Some(parent_block) => {
                    let mut events =
                        self.process_valid_block(orphan_block.clone(), Some(parent_block))?;
                    pending_events.append(&mut events);
                    let children = self.orphan_pool.take_children(&hash);
                    for child in children {
                        queue.push_back(child);
                    }
                }
                None => {
                    self.orphan_pool.add(orphan_block.clone())?;
                }
            }
        }

        Ok(pending_events)
    }

    fn process_valid_block(
        &mut self,
        block: Arc<Block>,
        parent: Option<Arc<Block>>,
    ) -> Result<Vec<BlockEvent>> {
        let parent_ref = parent.as_deref();
        if let Err(e) = self.validator.validate_header(&block, parent_ref) {
            self.publish_event(BlockEvent::ValidationFailed {
                block_hash: block.block_hash(),
                reason: e.to_string(),
            })
            .ok();
            return Err(e);
        }

        if let Err(e) = self.validator.validate_transactions(&block) {
            self.publish_event(BlockEvent::ValidationFailed {
                block_hash: block.block_hash(),
                reason: e.to_string(),
            })
            .ok();
            return Err(e);
        }

        if let Err(e) = self.validator.validate_consensus(&block, parent_ref) {
            self.publish_event(BlockEvent::ValidationFailed {
                block_hash: block.block_hash(),
                reason: e.to_string(),
            })
            .ok();
            return Err(e);
        }

        let block_work = self.validator.block_work(&block)?;
        let total_work = if let Some(parent_block) = parent.as_ref() {
            let parent_work = self
                .index
                .get_total_work(&parent_block.block_hash())
                .ok_or_else(|| ZetaError::InternalError("parent total work not found".into()))?;
            parent_work.checked_add(block_work).ok_or_else(|| {
                ZetaError::InternalError("total work overflow while importing block".into())
            })?
        } else {
            block_work
        };

        self.accept_block(block, total_work)
    }
}

impl BlockImportPipeline for DefaultChainManager {
    fn import_block(&mut self, block: Block) -> Result<Vec<BlockEvent>> {
        self.submit_block(block)
    }
}

impl ChainManager for DefaultChainManager {
    fn submit_block(&mut self, block: Block) -> Result<Vec<BlockEvent>> {
        let block_hash = block.block_hash();
        if self.index.contains(&block_hash) || self.orphan_pool.contains(&block_hash) {
            let event = BlockEvent::BlockRejected {
                block_hash,
                reason: "duplicate block".into(),
            };
            self.publish_event(event.clone())?;
            return Err(ZetaError::ValidationError("duplicate block".into()));
        }

        let block = Arc::new(block);
        if let Err(e) = self.validator.validate_structural(&block) {
            self.publish_event(BlockEvent::ValidationFailed {
                block_hash,
                reason: e.to_string(),
            })
            .ok();
            return Err(e);
        }

        if block.is_genesis() {
            let events = self.process_valid_block(block.clone(), None)?;
            return self.process_orphans(&block_hash, events);
        }

        let parent = self.index.get_by_hash(&block.header.previous_hash);
        if parent.is_none() {
            self.orphan_pool.add(block.clone())?;
            let orphan_event = BlockEvent::BlockOrphaned {
                block_hash,
                height: block.header.height,
                parent_hash: block.header.previous_hash,
            };
            self.publish_event(orphan_event.clone())?;
            return Ok(vec![orphan_event]);
        }

        let events = self.process_valid_block(block.clone(), parent)?;
        self.process_orphans(&block_hash, events)
    }

    fn current_state(&self) -> ChainState {
        self.chain_state.clone()
    }

    fn get_block(&self, hash: &Hash256) -> Option<Arc<Block>> {
        self.index.get_by_hash(hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::MemoryEventPublisher;
    use crate::fork::DefaultForkManager;
    use crate::index::MemoryBlockIndex;
    use crate::orphan::MemoryOrphanPool;
    use crate::validator::DefaultBlockValidator;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::network::Network;
    use zeta_common::timestamp::Timestamp;

    fn sample_genesis() -> Arc<Block> {
        let prev = Hash256::from([0u8; 32]);
        let txs = vec![];
        let merkle = zeta_merkle::merkle_root(&txs).unwrap();
        let header = crate::header::BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(0),
            1,
            0,
            BlockHeight::new(0),
            Network::Devnet,
            vec![],
        )
        .unwrap();
        Arc::new(Block::genesis(header, txs, vec![]).unwrap())
    }

    fn sample_child(previous_hash: Hash256, height: u64, timestamp: u64) -> Block {
        let txs = vec![Hash256::from([height as u8; 32])];
        let merkle = zeta_merkle::merkle_root(&txs).unwrap();
        let header = crate::header::BlockHeader::new(
            1,
            previous_hash,
            merkle,
            Timestamp::from_secs(timestamp),
            1,
            0,
            BlockHeight::new(height),
            Network::Devnet,
            vec![],
        )
        .unwrap();
        Block::new(header, txs, vec![]).unwrap()
    }

    struct MemoryStateStorage {
        state: std::sync::RwLock<ChainState>,
    }

    impl MemoryStateStorage {
        fn new(state: ChainState) -> Self {
            MemoryStateStorage {
                state: std::sync::RwLock::new(state),
            }
        }
    }

    impl ChainStateStorage for MemoryStateStorage {
        fn load(&self) -> Result<ChainState> {
            Ok(self.state.read().unwrap().clone())
        }

        fn save(&self, state: &ChainState) -> Result<()> {
            let mut guard = self.state.write().unwrap();
            *guard = state.clone();
            Ok(())
        }

        fn rollback(&self, height: u64) -> Result<ChainState> {
            let mut guard = self.state.write().unwrap();
            guard.best_height = BlockHeight::new(height);
            if height == 0 {
                guard.best_hash = guard.genesis_hash;
            }
            Ok(guard.clone())
        }
    }

    fn setup_manager() -> DefaultChainManager {
        let genesis = sample_genesis();
        let initial_state = ChainState::new(
            Network::Devnet,
            BlockHeight::new(0),
            genesis.block_hash(),
            1,
            1,
            Timestamp::from_secs(0),
            genesis.block_hash(),
        )
        .unwrap();
        let storage = Arc::new(MemoryStateStorage::new(initial_state));
        DefaultChainManager::new(
            Arc::new(DefaultBlockValidator::new()),
            Arc::new(MemoryBlockIndex::new()),
            Arc::new(MemoryOrphanPool::new()),
            Arc::new(DefaultForkManager::new()),
            Arc::new(MemoryEventPublisher::new()),
            storage,
            genesis,
        )
        .unwrap()
    }

    #[test]
    fn accepts_direct_extension() {
        let mut manager = setup_manager();
        let parent_hash = manager.current_state().best_hash;
        let block = sample_child(parent_hash, 1, 1);
        let events = manager.submit_block(block).unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], BlockEvent::BlockAccepted { .. }));
        assert_eq!(manager.current_state().best_height.as_u64(), 1);
    }

    #[test]
    fn stores_orphan_when_parent_missing() {
        let mut manager = setup_manager();
        let block = sample_child(Hash256::from([9u8; 32]), 1, 1);
        let events = manager.submit_block(block).unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], BlockEvent::BlockOrphaned { .. }));
    }

    #[test]
    fn detects_fork_and_reorganizes_on_stronger_chain() {
        let mut manager = setup_manager();
        let genesis_hash = manager.current_state().best_hash;
        let block_a = sample_child(genesis_hash, 1, 1);
        manager.submit_block(block_a.clone()).unwrap();

        let fork_block1 = sample_child(genesis_hash, 1, 2);
        let fork_block2 = sample_child(fork_block1.block_hash(), 2, 3);
        let events_a = manager.submit_block(fork_block1).unwrap();
        assert!(events_a
            .iter()
            .any(|e| matches!(e, BlockEvent::BlockAccepted { .. })));
        let events_b = manager.submit_block(fork_block2).unwrap();
        assert!(events_b
            .iter()
            .any(|e| matches!(e, BlockEvent::ChainReorganized { .. })));
        assert_eq!(manager.current_state().best_height.as_u64(), 2);
    }

    #[test]
    fn rejects_duplicate_block() {
        let mut manager = setup_manager();
        let parent_hash = manager.current_state().best_hash;
        let block = sample_child(parent_hash, 1, 1);
        manager.submit_block(block.clone()).unwrap();
        let err = manager.submit_block(block).unwrap_err();
        assert!(matches!(err, ZetaError::ValidationError(_)));
    }
}
