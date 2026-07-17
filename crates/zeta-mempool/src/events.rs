use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use zeta_common::result::Result;
use zeta_common::types::TransactionId;
use zeta_common::ZetaError;

/// Events emitted by the mempool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MempoolEvent {
    /// A transaction has been received for admission.
    TransactionReceived { txid: TransactionId },
    /// A transaction has entered validation.
    ValidationStarted { txid: TransactionId },
    /// A transaction passed validation.
    ValidationPassed { txid: TransactionId },
    /// A transaction failed validation.
    ValidationFailed { txid: TransactionId, reason: String },
    /// A transaction was accepted into the mempool.
    TransactionAccepted { txid: TransactionId },
    /// A transaction was rejected during validation.
    TransactionRejected { txid: TransactionId, reason: String },
    /// A transaction was rejected by local policy during validation.
    PolicyRejected { txid: TransactionId, reason: String },
    /// A transaction was removed from the mempool.
    TransactionRemoved { txid: TransactionId, reason: String },
    /// An orphan transaction was added to the orphan pool.
    OrphanAdded { txid: TransactionId },
    /// An orphan transaction was promoted into the mempool.
    OrphanPromoted { txid: TransactionId },
    /// A transaction was expired and removed from the mempool.
    TransactionExpired { txid: TransactionId },
    /// A confirmed transaction was removed from the mempool.
    TransactionConfirmed { txid: TransactionId },
    /// A double spend was detected.
    DoubleSpendDetected {
        txid: TransactionId,
        conflicting_with: Vec<TransactionId>,
    },
    /// A package was created for mining.
    PackageCreated { txids: Vec<TransactionId> },
}

impl fmt::Display for MempoolEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MempoolEvent::TransactionReceived { txid } => {
                write!(f, "TransactionReceived(txid={})", txid)
            }
            MempoolEvent::ValidationStarted { txid } => {
                write!(f, "ValidationStarted(txid={})", txid)
            }
            MempoolEvent::ValidationPassed { txid } => {
                write!(f, "ValidationPassed(txid={})", txid)
            }
            MempoolEvent::ValidationFailed { txid, reason } => {
                write!(f, "ValidationFailed(txid={}, reason={})", txid, reason)
            }
            MempoolEvent::TransactionAccepted { txid } => {
                write!(f, "TransactionAccepted(txid={})", txid)
            }
            MempoolEvent::TransactionRejected { txid, reason } => {
                write!(f, "TransactionRejected(txid={}, reason={})", txid, reason)
            }
            MempoolEvent::PolicyRejected { txid, reason } => {
                write!(f, "PolicyRejected(txid={}, reason={})", txid, reason)
            }
            MempoolEvent::TransactionRemoved { txid, reason } => {
                write!(f, "TransactionRemoved(txid={}, reason={})", txid, reason)
            }
            MempoolEvent::OrphanAdded { txid } => write!(f, "OrphanAdded(txid={})", txid),
            MempoolEvent::OrphanPromoted { txid } => {
                write!(f, "OrphanPromoted(txid={})", txid)
            }
            MempoolEvent::TransactionExpired { txid } => {
                write!(f, "TransactionExpired(txid={})", txid)
            }
            MempoolEvent::TransactionConfirmed { txid } => {
                write!(f, "TransactionConfirmed(txid={})", txid)
            }
            MempoolEvent::DoubleSpendDetected {
                txid,
                conflicting_with,
            } => write!(
                f,
                "DoubleSpendDetected(txid={}, conflicts={:?})",
                txid, conflicting_with
            ),
            MempoolEvent::PackageCreated { txids } => {
                write!(f, "PackageCreated(txids={:?})", txids)
            }
        }
    }
}

/// Event publisher abstraction for mempool events.
pub trait MempoolEventPublisher: Send + Sync {
    /// Publish an event to the configured event sink.
    fn publish(&self, event: MempoolEvent) -> Result<()>;
}

/// In-memory event publisher for unit tests and local services.
#[derive(Clone)]
pub struct MemoryMempoolEventPublisher {
    inner: Arc<RwLock<Vec<MempoolEvent>>>,
}

impl MemoryMempoolEventPublisher {
    /// Create a new in-memory publisher.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Vec::new())),
        }
    }

    fn read_guard(&self) -> Result<RwLockReadGuard<'_, Vec<MempoolEvent>>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::InternalError(format!("event publisher lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, Vec<MempoolEvent>>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::InternalError(format!("event publisher lock poisoned: {}", e)))
    }

    /// Return all published events.
    pub fn events(&self) -> Result<Vec<MempoolEvent>> {
        let guard = self.read_guard()?;
        Ok(guard.clone())
    }
}

impl Default for MemoryMempoolEventPublisher {
    fn default() -> Self {
        Self::new()
    }
}

impl MempoolEventPublisher for MemoryMempoolEventPublisher {
    fn publish(&self, event: MempoolEvent) -> Result<()> {
        let mut guard = self.write_guard()?;
        guard.push(event);
        Ok(())
    }
}
