use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::error::{P2PError, P2PResult};
use crate::peer::PeerId;

/// Events emitted by the P2P subsystem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkEvent {
    PeerConnected {
        peer_id: PeerId,
    },
    PeerDisconnected {
        peer_id: PeerId,
    },
    PeerBanned {
        peer_id: PeerId,
        reason: String,
    },
    PeerMisbehaving {
        peer_id: PeerId,
        reason: String,
    },
    HandshakeCompleted {
        peer_id: PeerId,
    },
    HandshakeFailed {
        peer_id: PeerId,
        reason: String,
    },
    BlockReceived {
        peer_id: PeerId,
        block_hash: [u8; 32],
    },
    BlockSent {
        peer_id: PeerId,
        block_hash: [u8; 32],
    },
    TransactionReceived {
        peer_id: PeerId,
        txid: [u8; 32],
    },
    TransactionSent {
        peer_id: PeerId,
        txid: [u8; 32],
    },
    HeadersReceived {
        peer_id: PeerId,
        count: usize,
    },
    SyncStarted {
        peer_id: PeerId,
    },
    SyncCompleted {
        peer_id: PeerId,
    },
}

impl fmt::Display for NetworkEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetworkEvent::PeerConnected { peer_id } => {
                write!(f, "PeerConnected(peer_id={})", peer_id)
            }
            NetworkEvent::PeerDisconnected { peer_id } => {
                write!(f, "PeerDisconnected(peer_id={})", peer_id)
            }
            NetworkEvent::PeerBanned { peer_id, reason } => {
                write!(f, "PeerBanned(peer_id={}, reason={})", peer_id, reason)
            }
            NetworkEvent::PeerMisbehaving { peer_id, reason } => {
                write!(f, "PeerMisbehaving(peer_id={}, reason={})", peer_id, reason)
            }
            NetworkEvent::HandshakeCompleted { peer_id } => {
                write!(f, "HandshakeCompleted(peer_id={})", peer_id)
            }
            NetworkEvent::HandshakeFailed { peer_id, reason } => {
                write!(f, "HandshakeFailed(peer_id={}, reason={})", peer_id, reason)
            }
            NetworkEvent::BlockReceived {
                peer_id,
                block_hash,
            } => write!(
                f,
                "BlockReceived(peer_id={}, block_hash={})",
                peer_id,
                hex::encode(block_hash)
            ),
            NetworkEvent::BlockSent {
                peer_id,
                block_hash,
            } => write!(
                f,
                "BlockSent(peer_id={}, block_hash={})",
                peer_id,
                hex::encode(block_hash)
            ),
            NetworkEvent::TransactionReceived { peer_id, txid } => write!(
                f,
                "TransactionReceived(peer_id={}, txid={})",
                peer_id,
                hex::encode(txid)
            ),
            NetworkEvent::TransactionSent { peer_id, txid } => write!(
                f,
                "TransactionSent(peer_id={}, txid={})",
                peer_id,
                hex::encode(txid)
            ),
            NetworkEvent::HeadersReceived { peer_id, count } => {
                write!(f, "HeadersReceived(peer_id={}, count={})", peer_id, count)
            }
            NetworkEvent::SyncStarted { peer_id } => {
                write!(f, "SyncStarted(peer_id={})", peer_id)
            }
            NetworkEvent::SyncCompleted { peer_id } => {
                write!(f, "SyncCompleted(peer_id={})", peer_id)
            }
        }
    }
}

/// Event publisher abstraction for P2P events.
pub trait NetworkEventPublisher: Send + Sync {
    /// Publish a network event.
    fn publish(&self, event: NetworkEvent) -> P2PResult<()>;
}

/// In-memory event publisher for tests and local integration.
#[derive(Clone)]
pub struct MemoryNetworkEventPublisher {
    inner: Arc<RwLock<Vec<NetworkEvent>>>,
}

impl MemoryNetworkEventPublisher {
    /// Create a new memory-backed event publisher.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(Vec::new())),
        }
    }

    fn read_guard(&self) -> P2PResult<RwLockReadGuard<'_, Vec<NetworkEvent>>> {
        self.inner
            .read()
            .map_err(|e| P2PError::InternalError(format!("event lock poisoned: {}", e)))
    }

    fn write_guard(&self) -> P2PResult<RwLockWriteGuard<'_, Vec<NetworkEvent>>> {
        self.inner
            .write()
            .map_err(|e| P2PError::InternalError(format!("event lock poisoned: {}", e)))
    }

    /// Return all events published so far.
    pub fn events(&self) -> P2PResult<Vec<NetworkEvent>> {
        Ok(self.read_guard()?.clone())
    }
}

impl Default for MemoryNetworkEventPublisher {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkEventPublisher for MemoryNetworkEventPublisher {
    fn publish(&self, event: NetworkEvent) -> P2PResult<()> {
        self.write_guard()?.push(event);
        Ok(())
    }
}
