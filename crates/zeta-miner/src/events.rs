use std::fmt;
use std::sync::{Arc, RwLock};

use zeta_common::hash::Hash256;
use zeta_common::result::Result as ZetaResult;

/// Events emitted by the mining engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MiningEvent {
    /// The miner has started.
    MiningStarted,
    /// The miner has stopped.
    MiningStopped,
    /// The miner has been paused.
    MiningPaused,
    /// The miner has resumed.
    MiningResumed,
    /// A new block template is available for mining.
    NewBlockTemplate { template_hash: Hash256, height: u64 },
    /// A new valid block has been found.
    BlockFound { block_hash: Hash256, nonce: u32 },
    /// A mining share was found and accepted.
    ShareFound { hash: Hash256, nonce: u32 },
    /// A mining share has been rejected.
    ShareRejected { hash: Hash256, nonce: u32 },
    /// The difficulty target changed.
    DifficultyChanged { bits: u32 },
    /// The reward parameters changed.
    RewardChanged { height: u64, reward: u64 },
    /// A worker thread has started.
    WorkerStarted { worker_id: usize },
    /// A worker thread has stopped.
    WorkerStopped { worker_id: usize },
    /// The miner hash rate has been updated.
    HashRateUpdated { hash_rate: u64 },
    /// The miner submitted a block for propagation.
    BlockSubmitted { block_hash: Hash256 },
}

impl fmt::Display for MiningEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MiningEvent::MiningStarted => write!(f, "MiningStarted"),
            MiningEvent::MiningStopped => write!(f, "MiningStopped"),
            MiningEvent::MiningPaused => write!(f, "MiningPaused"),
            MiningEvent::MiningResumed => write!(f, "MiningResumed"),
            MiningEvent::NewBlockTemplate {
                template_hash,
                height,
            } => write!(
                f,
                "NewBlockTemplate(hash={}, height={})",
                template_hash, height
            ),
            MiningEvent::BlockFound { block_hash, nonce } => {
                write!(f, "BlockFound(hash={}, nonce={})", block_hash, nonce)
            }
            MiningEvent::ShareFound { hash, nonce } => {
                write!(f, "ShareFound(hash={}, nonce={})", hash, nonce)
            }
            MiningEvent::ShareRejected { hash, nonce } => {
                write!(f, "ShareRejected(hash={}, nonce={})", hash, nonce)
            }
            MiningEvent::DifficultyChanged { bits } => {
                write!(f, "DifficultyChanged(bits={})", bits)
            }
            MiningEvent::RewardChanged { height, reward } => {
                write!(f, "RewardChanged(height={}, reward={})", height, reward)
            }
            MiningEvent::WorkerStarted { worker_id } => {
                write!(f, "WorkerStarted(id={})", worker_id)
            }
            MiningEvent::WorkerStopped { worker_id } => {
                write!(f, "WorkerStopped(id={})", worker_id)
            }
            MiningEvent::HashRateUpdated { hash_rate } => {
                write!(f, "HashRateUpdated(rate={})", hash_rate)
            }
            MiningEvent::BlockSubmitted { block_hash } => {
                write!(f, "BlockSubmitted(hash={})", block_hash)
            }
        }
    }
}

/// Event publisher abstraction for mining events.
pub trait MiningEventPublisher: Send + Sync {
    /// Publish an event to the configured sink.
    fn publish(&self, event: MiningEvent) -> ZetaResult<()>;
}

/// In-memory event publisher useful for tests.
#[derive(Clone)]
pub struct MemoryMiningEventPublisher {
    inner: Arc<RwLock<Vec<MiningEvent>>>,
}

impl MemoryMiningEventPublisher {
    /// Create a new in-memory event publisher.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Vec::new())),
        }
    }

    fn read_guard(&self) -> ZetaResult<std::sync::RwLockReadGuard<'_, Vec<MiningEvent>>> {
        self.inner.read().map_err(|e| {
            zeta_common::ZetaError::InternalError(format!("event publisher lock poisoned: {}", e))
        })
    }

    fn write_guard(&self) -> ZetaResult<std::sync::RwLockWriteGuard<'_, Vec<MiningEvent>>> {
        self.inner.write().map_err(|e| {
            zeta_common::ZetaError::InternalError(format!("event publisher lock poisoned: {}", e))
        })
    }

    /// Return all published events.
    pub fn events(&self) -> ZetaResult<Vec<MiningEvent>> {
        let guard = self.read_guard()?;
        Ok(guard.clone())
    }
}

impl Default for MemoryMiningEventPublisher {
    fn default() -> Self {
        Self::new()
    }
}

impl MiningEventPublisher for MemoryMiningEventPublisher {
    fn publish(&self, event: MiningEvent) -> ZetaResult<()> {
        let mut guard = self.write_guard()?;
        guard.push(event);
        Ok(())
    }
}
