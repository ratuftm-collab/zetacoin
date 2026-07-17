use std::str::FromStr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use zeta_block::{Block as ZetaBlock, Transaction};
use zeta_chain::chain_view::ChainView;
use zeta_common::hash::Hash256;
use zeta_mempool::Mempool;
use zeta_miner::Miner;
use zeta_p2p::peer::{PeerInfo, PeerManager};

use crate::error::{Result, RpcError};
use crate::types::{MempoolInfo, MiningInfo, NetworkInfo, NodeInfo, RpcBlock, RpcBlockHeader};

/// Provides node-specific information and lifecycle operations.
#[async_trait]
pub trait NodeProvider: Send + Sync {
    /// Return summary node information.
    async fn get_info(&self) -> Result<NodeInfo>;

    /// Return node uptime in seconds.
    async fn uptime(&self) -> Result<u64>;

    /// Trigger a node shutdown.
    async fn stop(&self) -> Result<()>;
}

/// Provides blockchain query operations for RPC methods.
#[async_trait]
pub trait ChainProvider: Send + Sync {
    /// Return the current block count.
    async fn get_block_count(&self) -> Result<u64>;

    /// Return the current best block hash.
    async fn get_best_block_hash(&self) -> Result<String>;

    /// Return the block hash for the requested height.
    async fn get_block_hash(&self, height: u64) -> Result<String>;

    /// Return block metadata for the requested hash.
    async fn get_block(&self, hash: &str) -> Result<RpcBlock>;

    /// Return block header metadata for the requested hash.
    async fn get_block_header(&self, hash: &str) -> Result<super::types::RpcBlockHeader>;

    /// Return all active chain tips.
    async fn get_chain_tips(&self) -> Result<Vec<String>>;

    /// Return the current chain difficulty.
    async fn get_difficulty(&self) -> Result<u64>;
}

/// Provides transaction submission and decoding operations.
#[async_trait]
pub trait TransactionProvider: Send + Sync {
    /// Submit a new transaction and return its transaction id.
    async fn submit_transaction(&self, transaction: Transaction) -> Result<String>;
}

/// Provides mempool introspection for RPC methods.
#[async_trait]
pub trait MempoolProvider: Send + Sync {
    /// Return the raw mempool transaction ids.
    async fn get_raw_mempool(&self) -> Result<Vec<String>>;

    /// Return current mempool metrics.
    async fn get_mempool_info(&self) -> Result<MempoolInfo>;
}

/// Provides mining-related RPC methods.
#[async_trait]
pub trait MinerProvider: Send + Sync {
    /// Return mining metrics.
    async fn get_mining_info(&self) -> Result<MiningInfo>;

    /// Submit a mined block for validation.
    async fn submit_block(&self, block: ZetaBlock) -> Result<()>;
}

/// Provides network information for RPC methods.
#[async_trait]
pub trait NetworkProvider: Send + Sync {
    /// Return current network metrics.
    async fn get_network_info(&self) -> Result<NetworkInfo>;

    /// Return peer details.
    async fn get_peer_info(&self) -> Result<Vec<PeerInfo>>;
}

/// Runtime RPC context with all provider dependencies.
#[derive(Clone)]
pub struct RpcContext {
    pub node_provider: Arc<dyn NodeProvider>,
    pub chain_provider: Arc<dyn ChainProvider>,
    pub transaction_provider: Arc<dyn TransactionProvider>,
    pub mempool_provider: Arc<dyn MempoolProvider>,
    pub miner_provider: Arc<dyn MinerProvider>,
    pub network_provider: Arc<dyn NetworkProvider>,
}

impl RpcContext {
    /// Create a new RPC context from explicit provider dependencies.
    pub fn new(
        node_provider: Arc<dyn NodeProvider>,
        chain_provider: Arc<dyn ChainProvider>,
        transaction_provider: Arc<dyn TransactionProvider>,
        mempool_provider: Arc<dyn MempoolProvider>,
        miner_provider: Arc<dyn MinerProvider>,
        network_provider: Arc<dyn NetworkProvider>,
    ) -> Self {
        Self {
            node_provider,
            chain_provider,
            transaction_provider,
            mempool_provider,
            miner_provider,
            network_provider,
        }
    }
}

/// RPC metrics collected by the HTTP server.
#[derive(Debug)]
pub struct RpcMetrics {
    total_requests: AtomicU64,
    successful_requests: AtomicU64,
    failed_requests: AtomicU64,
    active_connections: AtomicUsize,
}

impl Default for RpcMetrics {
    fn default() -> Self {
        Self {
            total_requests: AtomicU64::new(0),
            successful_requests: AtomicU64::new(0),
            failed_requests: AtomicU64::new(0),
            active_connections: AtomicUsize::new(0),
        }
    }
}

impl RpcMetrics {
    /// Increment the total request counter.
    pub fn inc_total_requests(&self) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment the successful request counter.
    pub fn inc_successful_requests(&self) {
        self.successful_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment the failed request counter.
    pub fn inc_failed_requests(&self) {
        self.failed_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment the active connection counter.
    pub fn inc_active_connections(&self) {
        self.active_connections.fetch_add(1, Ordering::Relaxed);
    }

    /// Decrement the active connection counter.
    pub fn dec_active_connections(&self) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Builder for [`RpcContext`].
pub struct RpcContextBuilder {
    node_provider: Option<Arc<dyn NodeProvider>>,
    chain_provider: Option<Arc<dyn ChainProvider>>,
    transaction_provider: Option<Arc<dyn TransactionProvider>>,
    mempool_provider: Option<Arc<dyn MempoolProvider>>,
    miner_provider: Option<Arc<dyn MinerProvider>>,
    network_provider: Option<Arc<dyn NetworkProvider>>,
}

impl Default for RpcContextBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl RpcContextBuilder {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            node_provider: None,
            chain_provider: None,
            transaction_provider: None,
            mempool_provider: None,
            miner_provider: None,
            network_provider: None,
        }
    }

    /// Set the node provider.
    pub fn node_provider(mut self, provider: Arc<dyn NodeProvider>) -> Self {
        self.node_provider = Some(provider);
        self
    }

    /// Set the chain provider.
    pub fn chain_provider(mut self, provider: Arc<dyn ChainProvider>) -> Self {
        self.chain_provider = Some(provider);
        self
    }

    /// Set the transaction provider.
    pub fn transaction_provider(mut self, provider: Arc<dyn TransactionProvider>) -> Self {
        self.transaction_provider = Some(provider);
        self
    }

    /// Set the mempool provider.
    pub fn mempool_provider(mut self, provider: Arc<dyn MempoolProvider>) -> Self {
        self.mempool_provider = Some(provider);
        self
    }

    /// Set the miner provider.
    pub fn miner_provider(mut self, provider: Arc<dyn MinerProvider>) -> Self {
        self.miner_provider = Some(provider);
        self
    }

    /// Set the network provider.
    pub fn network_provider(mut self, provider: Arc<dyn NetworkProvider>) -> Self {
        self.network_provider = Some(provider);
        self
    }

    /// Build the final context.
    pub fn build(self) -> Result<RpcContext> {
        let node_provider = self
            .node_provider
            .ok_or_else(|| RpcError::InternalError("missing node provider".into()))?;
        let chain_provider = self
            .chain_provider
            .ok_or_else(|| RpcError::InternalError("missing chain provider".into()))?;
        let transaction_provider = self
            .transaction_provider
            .ok_or_else(|| RpcError::InternalError("missing transaction provider".into()))?;
        let mempool_provider = self
            .mempool_provider
            .ok_or_else(|| RpcError::InternalError("missing mempool provider".into()))?;
        let miner_provider = self
            .miner_provider
            .ok_or_else(|| RpcError::InternalError("missing miner provider".into()))?;
        let network_provider = self
            .network_provider
            .ok_or_else(|| RpcError::InternalError("missing network provider".into()))?;

        Ok(RpcContext::new(
            node_provider,
            chain_provider,
            transaction_provider,
            mempool_provider,
            miner_provider,
            network_provider,
        ))
    }
}

fn transaction_id(transaction: &Transaction) -> Hash256 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&transaction.version.to_be_bytes());
    hasher.update(&transaction.lock_time.to_be_bytes());
    hasher.update(&transaction.nonce.to_be_bytes());
    hasher.update(&transaction.signature);
    hasher.update(&(transaction.inputs.len() as u32).to_be_bytes());
    for input in &transaction.inputs {
        hasher.update(input.prev_tx_hash.as_bytes());
        hasher.update(&input.prev_output_index.to_be_bytes());
        hasher.update(&(input.script.len() as u32).to_be_bytes());
        hasher.update(&input.script);
    }
    hasher.update(&(transaction.outputs.len() as u32).to_be_bytes());
    for output in &transaction.outputs {
        hasher.update(&output.value.to_be_bytes());
        hasher.update(output.recipient.as_bytes());
        hasher.update(&(output.script.len() as u32).to_be_bytes());
        hasher.update(&output.script);
    }
    let hash = hasher.finalize();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(hash.as_bytes());
    Hash256::from(bytes)
}

#[async_trait]
impl ChainProvider for Arc<dyn ChainView> {
    async fn get_block_count(&self) -> Result<u64> {
        self.best_height()
            .map(|height| height.as_u64())
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }

    async fn get_best_block_hash(&self) -> Result<String> {
        self.best_tip()
            .map(|hash| hash.to_hex())
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }

    async fn get_block_hash(&self, height: u64) -> Result<String> {
        let hashes = self
            .active_chain_hashes()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        hashes
            .get(height as usize)
            .map(|hash| hash.to_hex())
            .ok_or_else(|| RpcError::InvalidParams("height out of range".into()))
    }

    async fn get_block(&self, hash: &str) -> Result<RpcBlock> {
        let hash =
            Hash256::from_str(hash).map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let block = self
            .block(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let height = self
            .height(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let best_height = self
            .best_height()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let confirmations = best_height.saturating_sub(height).saturating_add(1);
        Ok(RpcBlock::from_chain_block(
            &block,
            &hash,
            height,
            confirmations,
        ))
    }

    async fn get_block_header(&self, hash: &str) -> Result<RpcBlockHeader> {
        let hash =
            Hash256::from_str(hash).map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let block = self
            .block(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let height = self
            .height(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let best_height = self
            .best_height()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let confirmations = best_height.saturating_sub(height).saturating_add(1);

        Ok(RpcBlockHeader {
            hash: hash.to_hex(),
            confirmations,
            height,
            version: block.header.version,
            previousblockhash: block.header.previous_hash.to_hex(),
            merkleroot: block.header.merkle_root.to_hex(),
            time: block.header.timestamp.as_secs(),
            difficulty: block.header.difficulty_target,
            nonce: block.header.nonce as u32,
        })
    }

    async fn get_chain_tips(&self) -> Result<Vec<String>> {
        let tips = self.tips().into_iter().map(|hash| hash.to_hex()).collect();
        Ok(tips)
    }

    async fn get_difficulty(&self) -> Result<u64> {
        let best_tip = self
            .best_tip()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let block = self
            .block(&best_tip)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        Ok(block.header.difficulty_target as u64)
    }
}

#[async_trait]
impl TransactionProvider for Arc<Mempool> {
    async fn submit_transaction(&self, transaction: Transaction) -> Result<String> {
        let txid = Arc::as_ref(self)
            .submit_transaction(transaction)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        Ok(txid.to_hex())
    }
}

#[async_trait]
impl MempoolProvider for Arc<Mempool> {
    async fn get_raw_mempool(&self) -> Result<Vec<String>> {
        let transactions = self.get_all();
        let txids = transactions
            .iter()
            .map(transaction_id)
            .map(|txid| txid.to_hex())
            .collect();
        Ok(txids)
    }

    async fn get_mempool_info(&self) -> Result<MempoolInfo> {
        Ok(MempoolInfo {
            size: self.size(),
            memory_usage: self.memory_usage(),
        })
    }
}

#[async_trait]
impl MinerProvider for Miner {
    async fn get_mining_info(&self) -> Result<MiningInfo> {
        Ok(MiningInfo {
            hash_rate: self.hash_rate(),
            active: true,
        })
    }

    async fn submit_block(&self, block: ZetaBlock) -> Result<()> {
        self.submit_block(block)
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }
}

#[async_trait]
impl MinerProvider for Arc<Miner> {
    async fn get_mining_info(&self) -> Result<MiningInfo> {
        Ok(MiningInfo {
            hash_rate: self.hash_rate(),
            active: true,
        })
    }

    async fn submit_block(&self, block: ZetaBlock) -> Result<()> {
        Arc::as_ref(self)
            .submit_block(block)
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }
}

#[async_trait]
impl NetworkProvider for Arc<dyn PeerManager> {
    async fn get_network_info(&self) -> Result<NetworkInfo> {
        Ok(NetworkInfo {
            protocol: "zeta".to_string(),
            connections: self.peer_count(),
        })
    }

    async fn get_peer_info(&self) -> Result<Vec<PeerInfo>> {
        Ok(self.peers())
    }
}
