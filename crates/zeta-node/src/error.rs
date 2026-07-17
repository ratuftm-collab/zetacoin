//! Node-level error types for ZetaCoin.
//!
//! All subsystem errors are converted into [`NodeError`] for uniform handling
//! in the node orchestration layer.

use thiserror::Error;

/// Errors that can occur in the ZetaCoin node.
#[derive(Debug, Error)]
pub enum NodeError {
    /// Configuration error.
    #[error("configuration error: {0}")]
    Config(String),

    /// Storage initialization or I/O error.
    #[error("storage error: {0}")]
    Storage(String),

    /// Chain manager or block processing error.
    #[error("chain error: {0}")]
    Chain(String),

    /// Mempool error.
    #[error("mempool error: {0}")]
    Mempool(String),

    /// Miner error.
    #[error("miner error: {0}")]
    Miner(String),

    /// P2P networking error.
    #[error("p2p error: {0}")]
    P2P(String),

    /// RPC server error.
    #[error("rpc error: {0}")]
    Rpc(String),

    /// Shutdown error.
    #[error("shutdown error: {0}")]
    Shutdown(String),

    /// Internal/unexpected error.
    #[error("internal error: {0}")]
    Internal(String),
}

/// Convenience result alias for node operations.
pub type NodeResult<T> = Result<T, NodeError>;

// ── Conversions from subsystem errors ────────────────────────────────────────

impl From<zeta_common::ZetaError> for NodeError {
    fn from(e: zeta_common::ZetaError) -> Self {
        NodeError::Internal(e.to_string())
    }
}

impl From<zeta_chain::ChainManagerError> for NodeError {
    fn from(e: zeta_chain::ChainManagerError) -> Self {
        NodeError::Chain(e.to_string())
    }
}

impl From<zeta_mempool::MempoolError> for NodeError {
    fn from(e: zeta_mempool::MempoolError) -> Self {
        NodeError::Mempool(e.to_string())
    }
}

impl From<zeta_miner::error::MinerError> for NodeError {
    fn from(e: zeta_miner::error::MinerError) -> Self {
        NodeError::Miner(e.to_string())
    }
}

impl From<zeta_p2p::P2PError> for NodeError {
    fn from(e: zeta_p2p::P2PError) -> Self {
        NodeError::P2P(e.to_string())
    }
}

impl From<zeta_rpc::error::RpcError> for NodeError {
    fn from(e: zeta_rpc::error::RpcError) -> Self {
        NodeError::Rpc(e.to_string())
    }
}
