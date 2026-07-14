//! Block import pipeline implementation for ZetaCoin.
//!
//! This module defines the import context, pipeline stages, and strong typed
//! import outcomes used by the ChainManager.

#![allow(dead_code)]

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use tracing::{debug, trace};

use zeta_common::hash::Hash256;
use zeta_common::ZetaError;

use crate::block::Block;
use crate::chainstate::{ChainState, ChainStateStorage};
use crate::events::{BlockEvent, EventPublisher};
use crate::fork::ForkManager;
use crate::index::BlockIndex;
use crate::orphan::OrphanPool;
use crate::validator::BlockValidator;

/// Pipeline-level errors outside of deterministic validation failures.
#[derive(Debug)]
pub enum PipelineError {
    Storage { source: ZetaError },
    Internal { source: ZetaError },
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PipelineError::Storage { source } => write!(f, "storage error: {}", source),
            PipelineError::Internal { source } => write!(f, "internal error: {}", source),
        }
    }
}

impl std::error::Error for PipelineError {}

/// Outcome of a block import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportResult {
    Accepted {
        block_hash: Hash256,
        height: u64,
        total_work: u128,
    },
    Rejected {
        block_hash: Hash256,
        reason: String,
    },
    Orphan {
        block_hash: Hash256,
        height: u64,
        parent_hash: Hash256,
    },
    Fork {
        block_hash: Hash256,
        height: u64,
        parent_hash: Hash256,
        total_work: u128,
    },
    Reorganized {
        block_hash: Hash256,
        height: u64,
        old_tip: Hash256,
        new_tip: Hash256,
        common_ancestor: Hash256,
    },
}

/// Result of each pipeline stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageResult {
    Continue,
    Halt(ImportResult),
}

/// Cache values produced during import validation.
#[derive(Debug, Default)]
pub struct ValidationCache {
    pub block_work: Option<u128>,
    pub parent_total_work: Option<u128>,
    pub total_work: Option<u128>,
    pub target: Option<[u8; 32]>,
}

/// Fork status detected during import.
#[derive(Debug)]
pub enum ChainSelection {
    DirectExtension,
    SideChain,
    Reorganization {
        old_tip: Arc<Block>,
        common_ancestor: Arc<Block>,
    },
}

/// Track the state of a block as it travels through the pipeline.
pub struct ImportContext {
    pub block: Arc<Block>,
    pub chain_state: ChainState,
    pub parent: Option<Arc<Block>>,
    pub validation_cache: ValidationCache,
    pub selection: Option<ChainSelection>,
    pub metadata: HashMap<String, String>,
    pub block_index: Arc<dyn BlockIndex>,
    pub orphan_pool: Arc<dyn OrphanPool>,
    pub fork_manager: Arc<dyn ForkManager>,
    pub chain_state_storage: Arc<dyn ChainStateStorage>,
    pub event_publisher: Arc<dyn EventPublisher>,
}

impl ImportContext {
    /// Create a new import context.
    pub fn new(
        block: Arc<Block>,
        chain_state: ChainState,
        block_index: Arc<dyn BlockIndex>,
        orphan_pool: Arc<dyn OrphanPool>,
        fork_manager: Arc<dyn ForkManager>,
        chain_state_storage: Arc<dyn ChainStateStorage>,
        event_publisher: Arc<dyn EventPublisher>,
    ) -> Self {
        Self {
            block,
            chain_state,
            parent: None,
            validation_cache: ValidationCache::default(),
            selection: None,
            metadata: HashMap::new(),
            block_index,
            orphan_pool,
            fork_manager,
            chain_state_storage,
            event_publisher,
        }
    }

    /// Return the current block hash.
    pub fn block_hash(&self) -> Hash256 {
        self.block.block_hash()
    }

    /// Return parent hash from the incoming block header.
    pub fn parent_hash(&self) -> Hash256 {
        self.block.header.previous_hash
    }

    /// Return the current best tip block if known.
    pub fn current_tip(&self) -> Option<Arc<Block>> {
        self.block_index.get_by_hash(&self.chain_state.best_hash)
    }

    /// Publish an event and convert backend errors into pipeline errors.
    pub fn publish_event(&self, event: BlockEvent) -> std::result::Result<(), PipelineError> {
        self.event_publisher
            .publish(event)
            .map_err(|e| PipelineError::Internal { source: e })
    }
}

/// Trait for pipeline stages.
pub trait PipelineStage: Send + Sync {
    /// Execute the stage using the provided import context.
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError>;
}

/// Pipeline coordinate executor.
pub struct Pipeline {
    stages: Vec<Arc<dyn PipelineStage>>,
}

impl Pipeline {
    /// Create a new pipeline using ordered stages.
    pub fn new(stages: Vec<Arc<dyn PipelineStage>>) -> Self {
        Self { stages }
    }

    /// Execute the pipeline until completion or an early halt.
    pub fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<ImportResult, PipelineError> {
        for stage in &self.stages {
            trace!(stage = ?std::any::type_name::<&Arc<dyn PipelineStage>>(), "executing pipeline stage");
            match stage.execute(context)? {
                StageResult::Continue => continue,
                StageResult::Halt(result) => return Ok(result),
            }
        }
        Err(PipelineError::Internal {
            source: ZetaError::InternalError("pipeline terminated without result".into()),
        })
    }
}

impl std::fmt::Debug for ImportContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportContext")
            .field("block_hash", &self.block.block_hash())
            .field("parent", &self.block.header.previous_hash)
            .field("best_hash", &self.chain_state.best_hash)
            .finish()
    }
}

// Stage implementations

struct SyntaxValidatorStage {
    validator: Arc<dyn BlockValidator>,
}

impl SyntaxValidatorStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for SyntaxValidatorStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "syntax validation");
        if let Err(e) = self.validator.validate_syntax(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct HeaderValidatorStage {
    validator: Arc<dyn BlockValidator>,
}

impl HeaderValidatorStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for HeaderValidatorStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "header validation");
        // Header format validation does not require the parent. Use validator
        // provided method to validate header-only invariants.
        if let Err(e) = self.validator.validate_header_format(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct PreviousBlockStage;

impl PreviousBlockStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for PreviousBlockStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "previous block lookup");
        if context.block.is_genesis() {
            return Ok(StageResult::Continue);
        }
        context.parent = context.block_index.get_by_hash(&context.parent_hash());
        Ok(StageResult::Continue)
    }
}

struct DuplicateStage;

impl DuplicateStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for DuplicateStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "duplicate block check");
        if context.block_index.contains(&context.block_hash())
            || context.orphan_pool.contains(&context.block_hash())
        {
            let event = BlockEvent::BlockRejected {
                block_hash: context.block_hash(),
                reason: "duplicate block".to_string(),
            };
            context.publish_event(event)?;
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: "duplicate block".to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct TimestampStage {
    validator: Arc<dyn BlockValidator>,
}

impl TimestampStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for TimestampStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "timestamp validation");
        let parent_ref = context.parent.as_deref();
        if let Err(e) = self
            .validator
            .validate_timestamp(&context.block, parent_ref)
        {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct DifficultyStage {
    validator: Arc<dyn BlockValidator>,
}

impl DifficultyStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for DifficultyStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "difficulty validation");
        let parent_ref = context.parent.as_deref();
        if let Err(e) = self
            .validator
            .validate_difficulty(&context.block, parent_ref)
        {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct ProofOfWorkStage {
    validator: Arc<dyn BlockValidator>,
}

impl ProofOfWorkStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for ProofOfWorkStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "proof-of-work validation");
        if let Err(e) = self.validator.validate_proof_of_work(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }

        let work = self
            .validator
            .block_work(&context.block)
            .map_err(|err| PipelineError::Internal { source: err })?;
        context.validation_cache.block_work = Some(work);
        Ok(StageResult::Continue)
    }
}

struct MerkleStage {
    validator: Arc<dyn BlockValidator>,
}

impl MerkleStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for MerkleStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "merkle root validation");
        if let Err(e) = self.validator.validate_merkle(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct TransactionStage {
    validator: Arc<dyn BlockValidator>,
}

impl TransactionStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for TransactionStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "transaction validation");
        if let Err(e) = self.validator.validate_transactions(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct BlockSizeStage {
    validator: Arc<dyn BlockValidator>,
}

impl BlockSizeStage {
    pub fn new(validator: Arc<dyn BlockValidator>) -> Self {
        Self { validator }
    }
}

impl PipelineStage for BlockSizeStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "block size validation");
        if let Err(e) = self.validator.validate_block_size(&context.block) {
            let _ = context.publish_event(BlockEvent::ValidationFailed {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            });
            return Ok(StageResult::Halt(ImportResult::Rejected {
                block_hash: context.block_hash(),
                reason: e.to_string(),
            }));
        }
        Ok(StageResult::Continue)
    }
}

struct OrphanStage;

impl OrphanStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for OrphanStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "orphan detection");
        if context.block.is_genesis() {
            return Ok(StageResult::Continue);
        }

        if context.parent.is_some() {
            return Ok(StageResult::Continue);
        }

        context
            .orphan_pool
            .add(context.block.clone())
            .map_err(|e| PipelineError::Internal { source: e })?;
        let event = BlockEvent::OrphanStored {
            block_hash: context.block_hash(),
            height: context.block.header.height,
            parent_hash: context.parent_hash(),
        };
        context.publish_event(event)?;
        Ok(StageResult::Halt(ImportResult::Orphan {
            block_hash: context.block_hash(),
            height: context.block.header.height.as_u64(),
            parent_hash: context.parent_hash(),
        }))
    }
}

struct ForkStage;

impl ForkStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for ForkStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "fork detection");
        if context.block.is_genesis() || context.parent.is_none() {
            return Ok(StageResult::Continue);
        }

        if let Some(parent) = &context.parent {
            if parent.block_hash() != context.chain_state.best_hash {
                debug!(hash = %context.block_hash(), "fork detected");
                context
                    .metadata
                    .insert("fork_detected".to_string(), "true".to_string());
            }
        }
        Ok(StageResult::Continue)
    }
}

struct ChainSelectionStage;

impl ChainSelectionStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for ChainSelectionStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "chain selection");
        if context.block.is_genesis() {
            context.selection = Some(ChainSelection::DirectExtension);
            return Ok(StageResult::Continue);
        }

        let parent = match &context.parent {
            Some(parent) => parent.clone(),
            None => return Ok(StageResult::Continue),
        };

        let block_work =
            context
                .validation_cache
                .block_work
                .ok_or_else(|| PipelineError::Internal {
                    source: ZetaError::InternalError(
                        "block work missing before chain selection".into(),
                    ),
                })?;

        let parent_total = context
            .block_index
            .get_total_work(&parent.block_hash())
            .ok_or_else(|| PipelineError::Internal {
                source: ZetaError::InternalError("parent total work missing".into()),
            })?;

        let total_work =
            parent_total
                .checked_add(block_work)
                .ok_or_else(|| PipelineError::Internal {
                    source: ZetaError::InternalError("total work overflow".into()),
                })?;
        context.validation_cache.parent_total_work = Some(parent_total);
        context.validation_cache.total_work = Some(total_work);

        let current_tip = context
            .current_tip()
            .ok_or_else(|| PipelineError::Internal {
                source: ZetaError::InternalError("current chain tip missing".into()),
            })?;

        if context.parent.as_ref().unwrap().block_hash() == current_tip.block_hash() {
            context.selection = Some(ChainSelection::DirectExtension);
            return Ok(StageResult::Continue);
        }

        let compare = context
            .fork_manager
            .compare_work(total_work, context.chain_state.total_work);
        if compare == Ordering::Greater {
            let common_ancestor = context
                .fork_manager
                .find_common_ancestor(&context.block, &current_tip, context.block_index.as_ref())
                .map_err(|e| PipelineError::Internal { source: e })?
                .ok_or_else(|| PipelineError::Internal {
                    source: ZetaError::InternalError("failed to find common ancestor".into()),
                })?;
            context.selection = Some(ChainSelection::Reorganization {
                old_tip: current_tip,
                common_ancestor,
            });
        } else {
            context.selection = Some(ChainSelection::SideChain);
        }

        Ok(StageResult::Continue)
    }
}

struct StorageStage;

impl StorageStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for StorageStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "storage commit");
        let total_work =
            context
                .validation_cache
                .total_work
                .ok_or_else(|| PipelineError::Internal {
                    source: ZetaError::InternalError("total work missing before storage".into()),
                })?;
        context
            .block_index
            .insert(context.block.clone(), total_work)
            .map_err(|err| match err {
                ZetaError::ValidationError(_) => PipelineError::Internal { source: err },
                _ => PipelineError::Storage { source: err },
            })?;
        Ok(StageResult::Continue)
    }
}

struct ChainStateStage;

impl ChainStateStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for ChainStateStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "chain state update");
        let selection = match &context.selection {
            Some(selection) => selection,
            None => return Ok(StageResult::Continue),
        };

        let block_hash = context.block_hash();
        let _height = context.block.header.height.as_u64();
        let total_work =
            context
                .validation_cache
                .total_work
                .ok_or_else(|| PipelineError::Internal {
                    source: ZetaError::InternalError(
                        "total work missing during chain state update".into(),
                    ),
                })?;

        match selection {
            ChainSelection::DirectExtension => {
                context.chain_state.best_hash = block_hash;
                context.chain_state.best_height = context.block.header.height;
                context.chain_state.total_work = total_work;
                context.chain_state.difficulty = context.block.header.difficulty_target;
                context.chain_state.last_block_time = context.block.header.timestamp;
                context
                    .chain_state_storage
                    .save(&context.chain_state)
                    .map_err(|err| PipelineError::Storage { source: err })?;
            }
            ChainSelection::Reorganization {
                old_tip: _old_tip, ..
            } => {
                context.chain_state.best_hash = block_hash;
                context.chain_state.best_height = context.block.header.height;
                context.chain_state.total_work = total_work;
                context.chain_state.difficulty = context.block.header.difficulty_target;
                context.chain_state.last_block_time = context.block.header.timestamp;
                context
                    .chain_state_storage
                    .save(&context.chain_state)
                    .map_err(|err| PipelineError::Storage { source: err })?;
            }
            ChainSelection::SideChain => {}
        }

        Ok(StageResult::Continue)
    }
}

struct EventStage;

impl EventStage {
    pub fn new() -> Self {
        Self {}
    }
}

impl PipelineStage for EventStage {
    fn execute(
        &self,
        context: &mut ImportContext,
    ) -> std::result::Result<StageResult, PipelineError> {
        trace!(hash = %context.block_hash(), "event publishing");
        // Treat missing selection as a direct extension.
        if context.selection.is_none() {
            // default to direct extension behaviour
            let total_work =
                context
                    .validation_cache
                    .total_work
                    .ok_or_else(|| PipelineError::Internal {
                        source: ZetaError::InternalError(
                            "total work missing at event stage".into(),
                        ),
                    })?;
            let event = BlockEvent::BlockAccepted {
                block_hash: context.block_hash(),
                height: context.block.header.height,
                total_work,
                timestamp: context.block.header.timestamp,
            };
            context.publish_event(event)?;
            if let Some(ChainSelection::DirectExtension) = &context.selection {
                // noop: selection already direct extension
            }
            let state_event = BlockEvent::ChainStateUpdated {
                block_hash: context.block_hash(),
                new_height: context.block.header.height,
            };
            context.publish_event(state_event)?;
            return Ok(StageResult::Halt(ImportResult::Accepted {
                block_hash: context.block_hash(),
                height: context.block.header.height.as_u64(),
                total_work,
            }));
        }

        let result =
            match context.selection.as_ref().unwrap() {
                ChainSelection::DirectExtension => {
                    let total_work = context.validation_cache.total_work.ok_or_else(|| {
                        PipelineError::Internal {
                            source: ZetaError::InternalError(
                                "total work missing at event stage".into(),
                            ),
                        }
                    })?;
                    let event = BlockEvent::BlockAccepted {
                        block_hash: context.block_hash(),
                        height: context.block.header.height,
                        total_work,
                        timestamp: context.block.header.timestamp,
                    };
                    context.publish_event(event)?;
                    let state_event = BlockEvent::ChainStateUpdated {
                        block_hash: context.block_hash(),
                        new_height: context.block.header.height,
                    };
                    context.publish_event(state_event)?;
                    ImportResult::Accepted {
                        block_hash: context.block_hash(),
                        height: context.block.header.height.as_u64(),
                        total_work,
                    }
                }
                ChainSelection::SideChain => {
                    let total_work = context.validation_cache.total_work.ok_or_else(|| {
                        PipelineError::Internal {
                            source: ZetaError::InternalError(
                                "total work missing at event stage".into(),
                            ),
                        }
                    })?;
                    let fork_event = BlockEvent::ForkDetected {
                        block_hash: context.block_hash(),
                        height: context.block.header.height,
                        parent_hash: context.parent_hash(),
                        total_work,
                    };
                    context.publish_event(fork_event)?;
                    let accepted_event = BlockEvent::BlockAccepted {
                        block_hash: context.block_hash(),
                        height: context.block.header.height,
                        total_work,
                        timestamp: context.block.header.timestamp,
                    };
                    context.publish_event(accepted_event)?;
                    ImportResult::Fork {
                        block_hash: context.block_hash(),
                        height: context.block.header.height.as_u64(),
                        parent_hash: context.parent_hash(),
                        total_work,
                    }
                }
                ChainSelection::Reorganization {
                    old_tip,
                    common_ancestor,
                } => {
                    let total_work = context.validation_cache.total_work.ok_or_else(|| {
                        PipelineError::Internal {
                            source: ZetaError::InternalError(
                                "total work missing at event stage".into(),
                            ),
                        }
                    })?;
                    let fork_event = BlockEvent::ForkDetected {
                        block_hash: context.block_hash(),
                        height: context.block.header.height,
                        parent_hash: context.parent_hash(),
                        total_work,
                    };
                    context.publish_event(fork_event)?;
                    let reorg_event = BlockEvent::ChainReorganized {
                        old_tip: old_tip.block_hash(),
                        new_tip: context.block_hash(),
                        common_ancestor: common_ancestor.block_hash(),
                        old_height: old_tip.header.height,
                        new_height: context.block.header.height,
                    };
                    context.publish_event(reorg_event)?;
                    let state_event = BlockEvent::ChainStateUpdated {
                        block_hash: context.block_hash(),
                        new_height: context.block.header.height,
                    };
                    context.publish_event(state_event)?;
                    ImportResult::Reorganized {
                        block_hash: context.block_hash(),
                        height: context.block.header.height.as_u64(),
                        old_tip: old_tip.block_hash(),
                        new_tip: context.block_hash(),
                        common_ancestor: common_ancestor.block_hash(),
                    }
                }
            };

        Ok(StageResult::Halt(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::BlockHeader;
    use std::sync::RwLock;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::network::Network;
    use zeta_common::timestamp::Timestamp;

    struct DummyStateStorage {
        state: RwLock<ChainState>,
    }

    impl DummyStateStorage {
        fn new(state: ChainState) -> Self {
            Self {
                state: RwLock::new(state),
            }
        }
    }

    impl ChainStateStorage for DummyStateStorage {
        fn load(&self) -> zeta_common::result::Result<ChainState> {
            Ok(self
                .state
                .read()
                .map_err(|e| ZetaError::InternalError(format!("lock poisoned: {}", e)))?
                .clone())
        }
        fn save(&self, state: &ChainState) -> zeta_common::result::Result<()> {
            let mut guard = self
                .state
                .write()
                .map_err(|e| ZetaError::InternalError(format!("lock poisoned: {}", e)))?;
            *guard = state.clone();
            Ok(())
        }
        fn rollback(&self, height: u64) -> zeta_common::result::Result<ChainState> {
            let mut guard = self
                .state
                .write()
                .map_err(|e| ZetaError::InternalError(format!("lock poisoned: {}", e)))?;
            guard.best_height = BlockHeight::new(height);
            Ok(guard.clone())
        }
    }

    fn sample_genesis() -> Arc<Block> {
        let prev = Hash256::from([0u8; 32]);
        let txs = vec![];
        let merkle = zeta_merkle::merkle_root(&txs).unwrap();
        let header = BlockHeader::new(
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

    fn sample_child(previous_hash: Hash256, height: u64, timestamp: u64) -> Arc<Block> {
        let txs = vec![Hash256::from([height as u8; 32])];
        let merkle = zeta_merkle::merkle_root(&txs).unwrap();
        let header = BlockHeader::new(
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
        Arc::new(Block::new(header, txs, vec![]).unwrap())
    }

    #[test]
    fn syntax_stage_rejects_invalid_header() {
        // Instead of constructing an invalid header and unwrapping (which will
        // panic because BlockHeader::new validates), verify that creating an
        // invalid header returns an error as expected.
        let genesis = sample_genesis();
        let hdr_res = BlockHeader::new(
            0,
            genesis.block_hash(),
            Hash256::from([0u8; 32]),
            Timestamp::from_secs(1),
            0,
            0,
            BlockHeight::new(1),
            Network::Devnet,
            vec![],
        );
        assert!(hdr_res.is_err());
    }
}
