//! Node lifecycle management for ZetaCoin.
//!
//! [`Node`] owns all running subsystems and provides `start()`, `stop()`, and
//! `run()` for lifecycle management. It is the primary entry point consumed by
//! `main.rs`.

use std::sync::Arc;
use std::time::Instant;

use tokio::sync::oneshot;
use tracing::{error, info, warn};

use zeta_chain::chain_view::ChainView;
use zeta_mempool::Mempool;
use zeta_miner::Miner;
use zeta_p2p::P2PService;
use zeta_rpc::{RpcServer, RpcServerHandle};

use crate::config::NodeConfig;
use crate::error::{NodeError, NodeResult};
use crate::health::NodeHealth;

/// The running ZetaCoin node.
///
/// Created via [`crate::builder::NodeBuilder`] and driven by [`Node::run()`].
#[allow(dead_code)]
pub struct Node {
    config: NodeConfig,
    chain_view: Arc<dyn ChainView>,
    mempool: Arc<Mempool>,
    miner: Option<Arc<Miner>>,
    p2p: Arc<P2PService>,
    rpc_server: Option<RpcServer>,
    rpc_handle: Option<RpcServerHandle>,
    started_at: Instant,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl Node {
    /// Create a new node from the provided assembled subsystems.
    ///
    /// Callers should use [`NodeBuilder`] instead of calling this directly.
    pub(crate) fn new(
        config: NodeConfig,
        chain_view: Arc<dyn ChainView>,
        mempool: Arc<Mempool>,
        miner: Option<Arc<Miner>>,
        p2p: Arc<P2PService>,
        rpc_server: RpcServer,
        started_at: Instant,
    ) -> Self {
        Self {
            config,
            chain_view,
            mempool,
            miner,
            p2p,
            rpc_server: Some(rpc_server),
            rpc_handle: None,
            started_at,
            shutdown_tx: None,
        }
    }

    /// Start all subsystems.
    ///
    /// Order:
    /// 1. P2P service
    /// 2. RPC server
    /// 3. Miner (if enabled)
    pub async fn start(&mut self) -> NodeResult<()> {
        info!("Starting ZetaCoin node...");

        // Start P2P
        info!("Starting P2P service on {}", self.config.network.bind_addr);
        let p2p = self.p2p.clone();
        tokio::spawn(async move {
            if let Err(e) = p2p.start().await {
                error!("P2P service error: {}", e);
            }
        });

        // Start RPC
        if let Some(rpc) = self.rpc_server.take() {
            info!(
                "Starting RPC server on {}:{}",
                self.config.rpc.host, self.config.rpc.port
            );
            let handle = rpc
                .start()
                .await
                .map_err(|e| NodeError::Rpc(e.to_string()))?;
            info!("RPC server listening on {}", handle.address);
            self.rpc_handle = Some(handle);
        }

        // Start miner (optional)
        if let Some(miner) = &self.miner {
            info!("Starting miner...");
            miner.start().map_err(|e| NodeError::Miner(e.to_string()))?;
        }

        info!("Node started successfully");
        Ok(())
    }

    /// Stop all subsystems gracefully.
    ///
    /// Order (reverse of start):
    /// 1. Stop miner
    /// 2. Stop RPC
    /// 3. Stop P2P
    pub async fn stop(&mut self) -> NodeResult<()> {
        info!("Stopping ZetaCoin node...");

        // Stop miner
        if let Some(miner) = &self.miner {
            info!("Stopping miner...");
            if let Err(e) = miner.stop() {
                warn!("Miner stop error: {}", e);
            }
        }

        // Stop RPC
        if let Some(handle) = self.rpc_handle.take() {
            info!("Stopping RPC server...");
            if let Err(e) = handle.shutdown().await {
                warn!("RPC shutdown error: {}", e);
            }
        }

        // Stop P2P
        info!("Stopping P2P service...");
        if let Err(e) = self.p2p.stop().await {
            warn!("P2P stop error: {}", e);
        }

        info!("Node stopped");
        Ok(())
    }

    /// Run the node until a shutdown signal is received.
    ///
    /// This method:
    /// 1. Starts all subsystems.
    /// 2. Blocks until the provided `shutdown_rx` fires.
    /// 3. Calls `stop()` to gracefully shut down.
    pub async fn run(mut self, shutdown_rx: oneshot::Receiver<()>) -> NodeResult<()> {
        self.start().await?;

        info!("Node running — waiting for shutdown signal...");
        // Wait for external shutdown signal
        let _ = shutdown_rx.await;

        info!("Shutdown signal received");
        self.stop().await?;
        Ok(())
    }

    /// Return a snapshot of the current node health metrics.
    pub fn health(&self) -> NodeHealth {
        let block_height = self
            .chain_view
            .best_height()
            .map(|h| h.as_u64())
            .unwrap_or(0);

        let peer_count = self.p2p.peer_count();
        let mempool_size = self.mempool.size();
        let (mining_active, hash_rate) = match &self.miner {
            Some(m) => (true, m.hash_rate()),
            None => (false, 0),
        };

        NodeHealth::new(
            block_height,
            peer_count,
            mempool_size,
            mining_active,
            hash_rate,
            self.started_at,
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::config::NodeConfig;

    // Note: Full node integration tests are in the `tests/` directory.
    // Unit tests here only test the types and compile-time behaviour.

    #[test]
    fn node_config_is_accessible() {
        let cfg = NodeConfig::default();
        assert_eq!(cfg.log_level, "info");
    }
}
