//! Internal blockchain event definitions and publisher abstractions.
//!
//! This module provides a backend-agnostic event system for the chain engine.

use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::ZetaError;

/// Events emitted by the core chain engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockEvent {
    /// A block has been successfully accepted into the block index.
    BlockAccepted {
        block_hash: Hash256,
        height: BlockHeight,
        total_work: u128,
        timestamp: Timestamp,
    },

    /// A block was rejected during the import pipeline.
    BlockRejected { block_hash: Hash256, reason: String },

    /// A block was accepted as an orphan because its parent is not present yet.
    BlockOrphaned {
        block_hash: Hash256,
        height: BlockHeight,
        parent_hash: Hash256,
    },

    /// A competing chain was detected that does not immediately extend the best chain.
    ForkDetected {
        block_hash: Hash256,
        height: BlockHeight,
        parent_hash: Hash256,
        total_work: u128,
    },

    /// The active chain was reorganized in favor of a stronger fork.
    ChainReorganized {
        old_tip: Hash256,
        new_tip: Hash256,
        common_ancestor: Hash256,
        old_height: BlockHeight,
        new_height: BlockHeight,
    },

    /// A block has been successfully connected to the active chain.
    BlockConnected {
        block_hash: Hash256,
        height: BlockHeight,
        total_work: u128,
        timestamp: Timestamp,
    },

    /// A block has been disconnected from the active chain.
    BlockDisconnected {
        block_hash: Hash256,
        height: BlockHeight,
        total_work: u128,
        timestamp: Timestamp,
    },

    /// A transaction was connected as part of a block.
    TransactionConnected {
        txid: Hash256,
        block_hash: Hash256,
        height: BlockHeight,
    },

    /// A transaction was disconnected as part of a block rollback.
    TransactionDisconnected {
        txid: Hash256,
        block_hash: Hash256,
        height: BlockHeight,
    },

    /// The chain tip was updated to a new block.
    ChainTipUpdated {
        new_tip: Hash256,
        new_height: BlockHeight,
    },

    /// The chain state was updated as a result of accepting a block.
    ChainStateUpdated {
        block_hash: Hash256,
        new_height: BlockHeight,
    },

    /// A validation stage failed for a block.
    ValidationFailed { block_hash: Hash256, reason: String },

    /// A block was stored in the orphan pool because its parent is missing.
    OrphanStored {
        block_hash: Hash256,
        height: BlockHeight,
        parent_hash: Hash256,
    },

    /// An orphan block was resolved when its parent arrived.
    OrphanResolved {
        block_hash: Hash256,
        height: BlockHeight,
        parent_hash: Hash256,
    },
}

impl fmt::Display for BlockEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BlockEvent::BlockAccepted { block_hash, height, total_work, timestamp } => write!(
                f,
                "BlockAccepted(hash={}, height={}, total_work={}, timestamp={})",
                block_hash, height.as_u64(), total_work, timestamp.as_secs()
            ),
            BlockEvent::BlockConnected { block_hash, height, total_work, timestamp } => write!(
                f,
                "BlockConnected(hash={}, height={}, total_work={}, timestamp={})",
                block_hash, height.as_u64(), total_work, timestamp.as_secs()
            ),
            BlockEvent::BlockDisconnected { block_hash, height, total_work, timestamp } => write!(
                f,
                "BlockDisconnected(hash={}, height={}, total_work={}, timestamp={})",
                block_hash, height.as_u64(), total_work, timestamp.as_secs()
            ),
            BlockEvent::TransactionConnected { txid, block_hash, height } => write!(
                f,
                "TransactionConnected(txid={}, block_hash={}, height={})",
                txid,
                block_hash,
                height.as_u64()
            ),
            BlockEvent::TransactionDisconnected { txid, block_hash, height } => write!(
                f,
                "TransactionDisconnected(txid={}, block_hash={}, height={})",
                txid,
                block_hash,
                height.as_u64()
            ),
            BlockEvent::ChainTipUpdated { new_tip, new_height } => write!(
                f,
                "ChainTipUpdated(new_tip={}, new_height={})",
                new_tip,
                new_height.as_u64()
            ),
            BlockEvent::BlockRejected { block_hash, reason } => write!(
                f,
                "BlockRejected(hash={}, reason={})",
                block_hash, reason
            ),
            BlockEvent::BlockOrphaned { block_hash, height, parent_hash } => write!(
                f,
                "BlockOrphaned(hash={}, height={}, parent={})",
                block_hash,
                height.as_u64(),
                parent_hash
            ),
            BlockEvent::ForkDetected { block_hash, height, parent_hash, total_work } => write!(
                f,
                "ForkDetected(hash={}, height={}, parent={}, total_work={})",
                block_hash,
                height.as_u64(),
                parent_hash,
                total_work
            ),
            BlockEvent::ChainReorganized { old_tip, new_tip, common_ancestor, old_height, new_height } => write!(
                f,
                "ChainReorganized(old_tip={}, new_tip={}, common_ancestor={}, old_height={}, new_height={})",
                old_tip,
                new_tip,
                common_ancestor,
                old_height.as_u64(),
                new_height.as_u64()
            ),
            BlockEvent::ChainStateUpdated { block_hash, new_height } => write!(
                f,
                "ChainStateUpdated(hash={}, new_height={})",
                block_hash,
                new_height.as_u64()
            ),
            BlockEvent::OrphanStored { block_hash, height, parent_hash } => write!(
                f,
                "OrphanStored(hash={}, height={}, parent={})",
                block_hash,
                height.as_u64(),
                parent_hash
            ),
            BlockEvent::OrphanResolved { block_hash, height, parent_hash } => write!(
                f,
                "OrphanResolved(hash={}, height={}, parent={})",
                block_hash,
                height.as_u64(),
                parent_hash
            ),
            BlockEvent::ValidationFailed { block_hash, reason } => write!(
                f,
                "ValidationFailed(hash={}, reason={})",
                block_hash,
                reason
            ),
        }
    }
}

/// Event publisher abstraction used by the chain engine.
///
/// Implementations may record events in-memory for tests or forward them to
/// downstream consumers without exposing networking dependencies.
pub trait EventPublisher: Send + Sync {
    /// Publish an event to the configured subscriber list.
    fn publish(&self, event: BlockEvent) -> Result<()>;

    /// Retrieve a snapshot of published events.
    fn events(&self) -> Result<Vec<BlockEvent>>;
}

/// Simple in-memory event publisher suitable for unit tests and internal chain
/// engine orchestration.
pub struct MemoryEventPublisher {
    inner: Arc<RwLock<Vec<BlockEvent>>>,
}

impl MemoryEventPublisher {
    /// Create a new memory-backed publisher.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Vec::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, Vec<BlockEvent>>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::InternalError(format!("event publisher lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, Vec<BlockEvent>>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::InternalError(format!("event publisher lock poisoned: {}", e)))
    }
}

impl EventPublisher for MemoryEventPublisher {
    fn publish(&self, event: BlockEvent) -> Result<()> {
        let mut guard = self.write_guard()?;
        guard.push(event);
        Ok(())
    }

    fn events(&self) -> Result<Vec<BlockEvent>> {
        let guard = self.read_guard()?;
        Ok(guard.clone())
    }
}

impl Default for MemoryEventPublisher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::timestamp::Timestamp;

    #[test]
    fn memory_event_publisher_records_events() {
        let publisher = MemoryEventPublisher::new();
        let event = BlockEvent::BlockAccepted {
            block_hash: Hash256::from([1u8; 32]),
            height: BlockHeight::new(1),
            total_work: 100,
            timestamp: Timestamp::from_secs(1),
        };
        publisher.publish(event.clone()).unwrap();
        let events = publisher.events().unwrap();
        assert_eq!(events, vec![event]);
    }
}
