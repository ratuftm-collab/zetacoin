//! NodeBuilder — assembles all subsystems into a runnable Node.
//!
//! The builder is the single point of dependency injection. It constructs and
//! wires up storage, chain state, chain view, block connector, chain manager,
//! mempool, miner, P2P, and RPC in the correct order.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tracing::info;

use zeta_chain::{
    block_connect::BlockConnectorBuilder,
    block_index::MemoryBlockIndex,
    chain_manager::ChainManagerBuilder,
    chain_view::ChainViewBuilder,
    chainstate::{ChainState, ChainStateStorage, MemoryChainStateStorage},
    coin_database::CoinDatabase,
    events::MemoryEventPublisher,
    fork_tree::ForkTree,
    genesis::{GenesisBuilder, GenesisConfig},
    storage::{BlockStorage, MemoryUTXOStorage, MemoryWriteBatch},
    transaction_repository::MemoryTransactionRepository,
    utxo_set::UTXOSet,
    BlockIndex,
};
use zeta_common::{hash::Hash256, height::BlockHeight, network::Network, timestamp::Timestamp};
use zeta_mempool::{MemoryMempoolEventPublisher, Mempool, MempoolConfig, NoOpMempoolMetrics};
use zeta_miner::{config::MinerConfig, events::MemoryMiningEventPublisher, Miner};
use zeta_p2p::{P2PConfigBuilder, P2PService, P2PServiceBuilder};
use zeta_rpc::{context::RpcContextBuilder, RpcConfig as SubRpcConfig, RpcServer};

use crate::config::NodeConfig;
use crate::error::{NodeError, NodeResult};
use crate::node::Node;
use crate::providers::{
    ChainViewWrapper, MempoolWrapper, MinerBlockSubmitter, MinerChainBridge, MinerTxProvider,
    NoMinerProvider, NodeHandle, P2PChainBridge, P2PMempoolBridge, PeerManagerWrapper,
};

/// Builder that assembles a complete ZetaCoin node from configuration.
pub struct NodeBuilder {
    config: NodeConfig,
}

impl NodeBuilder {
    /// Create a new node builder with default config.
    pub fn new() -> Self {
        Self {
            config: NodeConfig::default(),
        }
    }

    /// Set the node configuration.
    pub fn with_config(mut self, config: NodeConfig) -> Self {
        self.config = config;
        self
    }

    /// Build the node from configuration.
    pub fn build(self) -> NodeResult<Node> {
        let started_at = Instant::now();
        let config = self.config;

        info!("Building ZetaCoin node...");

        // ── 1. Ensure data directory exists ───────────────────────────────────
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| NodeError::Storage(format!("failed to create data dir: {}", e)))?;

        // ── 2. Open RocksDB storage ───────────────────────────────────────────
        let db_path = Self::build_db_path(&config);
        std::fs::create_dir_all(&db_path)
            .map_err(|e| NodeError::Storage(format!("failed to create db dir: {}", e)))?;
        let storage = zeta_chain::RocksDbStorage::open(&db_path)
            .map_err(|e| NodeError::Storage(e.to_string()))?;
        let storage = Arc::new(storage);
        info!("Storage opened at {}", db_path.display());

        // ── 3. In-memory data structures ──────────────────────────────────────
        let block_index: Arc<MemoryBlockIndex> = Arc::new(MemoryBlockIndex::new());
        let fork_tree: Arc<ForkTree> = Arc::new(ForkTree::new());
        let event_publisher: Arc<MemoryEventPublisher> = Arc::new(MemoryEventPublisher::new());
        let write_batch = Arc::new(MemoryWriteBatch::new());
        let tx_repo = Arc::new(MemoryTransactionRepository::new());

        // ── 4. Chain state — load existing or create genesis ──────────────────
        let chain_state_storage = Self::init_chain_state(&config, &block_index, &storage)?;

        // ── 5. ChainView ──────────────────────────────────────────────────────
        let chain_view: Arc<dyn zeta_chain::chain_view::ChainView> = Arc::new(
            ChainViewBuilder::new()
                .with_block_index(block_index.clone())
                .with_fork_tree(fork_tree.clone())
                .with_chain_state_storage(chain_state_storage.clone())
                .build()
                .map_err(|e| NodeError::Chain(e.to_string()))?,
        );

        // ── 6. UTXOSet (implements CoinView) ──────────────────────────────────
        let utxo_db = CoinDatabase::new(Box::new(MemoryUTXOStorage::new()));
        let utxo_set = Arc::new(UTXOSet::new(utxo_db));

        // ── 7. BlockConnector ─────────────────────────────────────────────────
        let block_connector = Arc::new(
            BlockConnectorBuilder::default()
                .with_coin_view(utxo_set.clone())
                .with_chain_state_storage(chain_state_storage.clone())
                .with_undo_storage(storage.clone())
                .with_metadata_storage(storage.clone())
                .with_event_publisher(event_publisher.clone())
                .with_write_batch(write_batch.clone())
                .with_transaction_repository(tx_repo.clone())
                .build()
                .map_err(|e| NodeError::Chain(e.to_string()))?,
        );

        // If this is a fresh database with genesis saved but not yet applied to the
        // coin view (UTXO set), attempt to apply the genesis block so subsequent
        // block connections have the expected UTXOs available.
        if let Ok(state) = chain_state_storage.load() {
            if state.best_height.as_u64() == 0 {
                if let Some(entry) = block_index.get(&state.best_hash) {
                    match entry.read() {
                        Ok(guard) => {
                            let genesis_block = guard.block.clone();
                            if let Err(e) = block_connector
                                .connect_block_with_internal_state(genesis_block.clone())
                            {
                                tracing::warn!(
                                    "failed to connect genesis block to UTXO set: {}",
                                    e
                                );
                            } else {
                                tracing::info!(
                                    "genesis block applied to UTXO set: {}",
                                    state.best_hash.to_hex()
                                );
                            }
                        }
                        Err(e) => {
                            tracing::warn!("block index lock poisoned when applying genesis: {}", e)
                        }
                    }
                }
            }
        }

        // ── 8. ChainManager ───────────────────────────────────────────────────
        let chain_manager = ChainManagerBuilder::new()
            .with_block_index(block_index.clone())
            .with_fork_tree(fork_tree.clone())
            .with_block_connector(block_connector)
            .with_chain_state_storage(chain_state_storage.clone())
            .with_metadata_storage(storage.clone())
            .with_event_publisher(event_publisher.clone())
            .with_write_batch(write_batch.clone())
            .with_chain_view(chain_view.clone())
            .build()
            .map_err(|e| NodeError::Chain(e.to_string()))?;
        let chain_manager = Arc::new(Mutex::new(chain_manager));
        info!("ChainManager initialized");

        // ── 9. Mempool ────────────────────────────────────────────────────────
        let mempool_event_publisher = Arc::new(MemoryMempoolEventPublisher::new());
        let mempool_utxo_db = CoinDatabase::new(Box::new(MemoryUTXOStorage::new()));
        let mempool_utxo_set = Arc::new(UTXOSet::new(mempool_utxo_db));

        let mempool = Mempool::builder()
            .with_chain_view(chain_view.clone())
            .with_coin_view(mempool_utxo_set)
            .with_transaction_repository(tx_repo)
            .with_metadata_storage(storage.clone())
            .with_write_batch(write_batch.clone())
            .with_event_publisher(mempool_event_publisher)
            .with_config(MempoolConfig::default())
            .with_metrics(Arc::new(NoOpMempoolMetrics))
            .build()
            .map_err(|e| NodeError::Mempool(e.to_string()))?;
        let mempool = Arc::new(mempool);
        info!("Mempool initialized");

        // ── 10. P2P Service ───────────────────────────────────────────────────
        let p2p_config = P2PConfigBuilder::new()
            .listen_address(config.network.bind_addr)
            .max_peers(config.network.max_peers)
            .max_inbound_peers(config.network.max_inbound_peers)
            .max_outbound_peers(config.network.max_outbound_peers)
            .bootstrap_peers(config.network.bootstrap_peers.clone())
            .build()
            .map_err(|e| NodeError::P2P(e.to_string()))?;

        let p2p: Arc<P2PService> = P2PServiceBuilder::new()
            .config(p2p_config)
            .chain_provider(Arc::new(P2PChainBridge::new(
                chain_manager.clone(),
                Some(mempool.clone()),
            )))
            .mempool_provider(Arc::new(P2PMempoolBridge::new(mempool.clone())))
            .build()
            .map_err(|e| NodeError::P2P(e.to_string()))?;
        info!("P2PService initialized");

        // ── 11. Miner (optional) ──────────────────────────────────────────────
        let miner: Option<Arc<Miner>> = if config.mining.enabled {
            let miner_config = Self::build_miner_config(&config)?;
            let miner = Miner::builder()
                .with_config(miner_config)
                .with_transaction_provider(Arc::new(MinerTxProvider::new(mempool.clone())))
                .with_chain_provider(Arc::new(MinerChainBridge::new(chain_view.clone())))
                .with_block_submitter(Arc::new(MinerBlockSubmitter::new(
                    chain_manager.clone(),
                    chain_view.clone(),
                    Some(mempool.clone()),
                    Some(p2p.clone()),
                )))
                .with_event_publisher(Arc::new(MemoryMiningEventPublisher::new()))
                .build()
                .map_err(|e| NodeError::Miner(e.to_string()))?;
            info!("Miner initialized (enabled)");
            Some(Arc::new(miner))
        } else {
            info!("Miner disabled");
            None
        };

        // ── 12. RPC Context & Server ──────────────────────────────────────────
        let rpc_cfg = {
            let b = SubRpcConfig::builder()
                .host(config.rpc.host.clone())
                .port(config.rpc.port)
                .max_body_size(config.rpc.max_body_size);
            match &config.rpc.auth_token {
                Some(token) => b.auth_token(token.clone()).build(),
                None => b.build(),
            }
        };

        let node_handle: Arc<NodeHandle> =
            Arc::new(NodeHandle::new(started_at, chain_view.clone()));

        // Create RPC context with providers
        // Use MempoolWrapper to adapt Arc<Mempool> to trait objects and relay transactions when possible.
        let tx_provider: Arc<dyn zeta_rpc::TransactionProvider> =
            Arc::new(MempoolWrapper::new(mempool.clone(), Some(p2p.clone())));
        let mempool_provider: Arc<dyn zeta_rpc::MempoolProvider> =
            Arc::new(MempoolWrapper::new(mempool.clone(), Some(p2p.clone())));

        let miner_provider: Arc<dyn zeta_rpc::MinerProvider> = if let Some(miner) = &miner {
            miner.clone()
        } else {
            Arc::new(NoMinerProvider)
        };

        let rpc_context = RpcContextBuilder::new()
            .node_provider(node_handle)
            .chain_provider(Arc::new(ChainViewWrapper::new(chain_view.clone())))
            .transaction_provider(tx_provider)
            .mempool_provider(mempool_provider)
            .miner_provider(miner_provider)
            .network_provider(Arc::new(PeerManagerWrapper::new(p2p.clone())))
            .build()
            .map_err(|e| NodeError::Rpc(e.to_string()))?;

        let rpc_server: RpcServer = RpcServer::builder()
            .config(rpc_cfg)
            .context(Arc::new(rpc_context))
            .build()
            .map_err(|e| NodeError::Rpc(e.to_string()))?;
        info!(
            "RPC server initialized on {}:{}",
            config.rpc.host, config.rpc.port
        );

        Ok(Node::new(
            config, chain_view, mempool, miner, p2p, rpc_server, started_at,
        ))
    }

    // ── Private helpers ───────────────────────────────────────────────────────

    fn build_db_path(config: &NodeConfig) -> PathBuf {
        config.data_dir.join(&config.storage.db_path)
    }

    /// Initialize chain state storage.
    ///
    /// Loads existing metadata from RocksDB on restart, or creates the genesis
    /// block on a fresh database so we don't re-create it on every run.
    fn init_chain_state(
        _config: &NodeConfig,
        block_index: &Arc<MemoryBlockIndex>,
        storage: &Arc<zeta_chain::RocksDbStorage>,
    ) -> NodeResult<Arc<MemoryChainStateStorage>> {
        use zeta_chain::storage::MetadataStorage;

        // Try to load existing metadata
        if let Some(meta) = storage
            .load_metadata()
            .map_err(|e| NodeError::Storage(e.to_string()))?
        {
            info!(
                "Existing chain state found at height {}",
                meta.best_height.as_u64()
            );
            let chain_state = ChainState::new(
                Network::Devnet,
                meta.best_height,
                meta.best_hash,
                meta.total_work,
                1,
                Timestamp::from_secs(0),
                meta.best_hash, // best_hash doubles as genesis_hash on resume
            )
            .map_err(|e| NodeError::Storage(e.to_string()))?;
            return Ok(Arc::new(
                MemoryChainStateStorage::new(chain_state)
                    .map_err(|e| NodeError::Storage(e.to_string()))?,
            ));
        }

        // Fresh database — build genesis block
        info!("No existing chain state — creating genesis block");
        let genesis_cfg = GenesisConfig {
            chain_id: Network::Devnet,
            ..GenesisConfig::default()
        };
        let genesis = GenesisBuilder::new(genesis_cfg)
            .build()
            .map_err(|e| NodeError::Chain(e.to_string()))?;
        let genesis_hash = genesis.block_hash();
        let genesis_arc = Arc::new(genesis);

        // Insert into block index
        block_index
            .insert(genesis_arc.clone(), 1)
            .map_err(|e| NodeError::Chain(e.to_string()))?;

        // Persist to RocksDB
        storage
            .save_block(genesis_arc.clone())
            .map_err(|e| NodeError::Storage(e.to_string()))?;
        storage
            .save_best_hash(genesis_hash)
            .map_err(|e| NodeError::Storage(e.to_string()))?;
        storage
            .save_best_height(BlockHeight::new(0))
            .map_err(|e| NodeError::Storage(e.to_string()))?;
        storage
            .save_chain_work(1)
            .map_err(|e| NodeError::Storage(e.to_string()))?;

        let chain_state = ChainState::new(
            Network::Devnet,
            BlockHeight::new(0),
            genesis_hash,
            1,
            1,
            Timestamp::from_secs(0),
            genesis_hash,
        )
        .map_err(|e| NodeError::Chain(e.to_string()))?;

        info!("Genesis block created: {}", genesis_hash.to_hex());
        Ok(Arc::new(
            MemoryChainStateStorage::new(chain_state)
                .map_err(|e| NodeError::Chain(e.to_string()))?,
        ))
    }

    fn build_miner_config(config: &NodeConfig) -> NodeResult<MinerConfig> {
        let addr_bytes = hex::decode(&config.mining.mining_address)
            .map_err(|e| NodeError::Config(format!("invalid mining address: {}", e)))?;
        if addr_bytes.len() != 32 {
            return Err(NodeError::Config(
                "mining address must be a 32-byte hex string (64 hex chars)".into(),
            ));
        }
        let mut recipient = [0u8; 32];
        recipient.copy_from_slice(&addr_bytes);

        Ok(MinerConfig {
            block_version: config.mining.block_version,
            max_workers: config.mining.worker_threads.max(1),
            coinbase_recipient: Hash256::from(recipient),
            template_refresh: std::time::Duration::from_secs(
                config.mining.template_refresh_secs.max(1),
            ),
            ..MinerConfig::default()
        })
    }
}

impl Default for NodeBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NodeConfig;

    #[test]
    fn builder_default_creates_valid_config() {
        let builder = NodeBuilder::new();
        assert_eq!(builder.config.log_level, "info");
    }

    #[test]
    fn builder_with_config_sets_config() {
        let cfg = NodeConfig {
            log_level: "debug".to_string(),
            ..Default::default()
        };
        let builder = NodeBuilder::new().with_config(cfg);
        assert_eq!(builder.config.log_level, "debug");
    }

    #[test]
    fn build_db_path_joins_data_dir() {
        let cfg = NodeConfig {
            data_dir: PathBuf::from("/tmp/test-node"),
            ..Default::default()
        };
        let path = NodeBuilder::build_db_path(&cfg);
        assert_eq!(path, PathBuf::from("/tmp/test-node/chaindata"));
    }

    #[test]
    fn miner_config_invalid_address_returns_error() {
        let mut cfg = NodeConfig::default();
        cfg.mining.enabled = true;
        cfg.mining.mining_address = "not-hex!".to_string();
        let result = NodeBuilder::build_miner_config(&cfg);
        assert!(result.is_err());
    }

    #[test]
    fn miner_config_short_address_returns_error() {
        let mut cfg = NodeConfig::default();
        cfg.mining.enabled = true;
        cfg.mining.mining_address = hex::encode([0u8; 16]);
        let result = NodeBuilder::build_miner_config(&cfg);
        assert!(result.is_err());
    }

    #[test]
    fn miner_config_valid_address() {
        let mut cfg = NodeConfig::default();
        cfg.mining.enabled = true;
        cfg.mining.mining_address = hex::encode([1u8; 32]);
        let result = NodeBuilder::build_miner_config(&cfg);
        assert!(result.is_ok());
    }
}
