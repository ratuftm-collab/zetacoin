use bincode::error::{DecodeError, EncodeError};
use thiserror::Error;

/// Result type returned by zeta-p2p operations.
pub type P2PResult<T> = std::result::Result<T, P2PError>;

/// Errors produced by the ZetaCoin P2P subsystem.
#[derive(Error, Debug)]
pub enum P2PError {
    /// Invalid configuration or builder state.
    #[error("invalid configuration: {0}")]
    InvalidConfiguration(String),

    /// Transport-level failure.
    #[error("transport error: {0}")]
    TransportError(String),

    /// Peer handshake failed.
    #[error("handshake failed: {0}")]
    HandshakeFailed(String),

    /// Serialization or deserialization error.
    #[error("serialization error: {0}")]
    SerializationError(String),

    /// Peer not found.
    #[error("peer not found: {0}")]
    PeerNotFound(String),

    /// Maximum peer limit reached.
    #[error("maximum peer limit reached")]
    MaxPeersReached,

    /// The peer is already connected.
    #[error("already connected: {0}")]
    AlreadyConnected(String),

    /// Connection failed.
    #[error("connection failed: {0}")]
    ConnectionFailed(String),

    /// Protocol violation detected.
    #[error("protocol violation: {0}")]
    ProtocolViolation(String),

    /// I/O error.
    #[error("I/O error: {0}")]
    IoError(String),

    /// Internal error.
    #[error("internal error: {0}")]
    InternalError(String),
}

impl From<std::io::Error> for P2PError {
    fn from(error: std::io::Error) -> Self {
        P2PError::IoError(error.to_string())
    }
}

impl From<EncodeError> for P2PError {
    fn from(error: EncodeError) -> Self {
        P2PError::SerializationError(error.to_string())
    }
}

impl From<DecodeError> for P2PError {
    fn from(error: DecodeError) -> Self {
        P2PError::SerializationError(error.to_string())
    }
}

impl From<zeta_common::ZetaError> for P2PError {
    fn from(error: zeta_common::ZetaError) -> Self {
        P2PError::InternalError(error.to_string())
    }
}
