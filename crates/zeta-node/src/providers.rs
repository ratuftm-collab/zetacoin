//! Provider bridge implementations for ZetaCoin node.
//!
//! Most RPC trait implementations are provided in `zeta_rpc::context` for
//! `Arc<dyn ChainView>`, `Arc<Mempool>`, `Arc<Miner>`, and `Arc<dyn PeerManager>`.
//!
//! This module only provides the additional bridges that are not covered there:
//! - [`NodeHandle`]: `NodeProvider` impl for node info/uptime.
//! - [`NoMinerProvider`]: `MinerProvider` stub when mining is disabled.
//! - P2P relay bridges: `ChainProvider` and `MempoolProvider` for block/tx ingestion.
//! - Miner provider bridges: `TransactionProvider`, `ChainProvider`, `BlockSubmitter`.

use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use tracing::warn;

use zeta_block::{Block as MinerBlock, Transaction};
use zeta_chain::{chain_view::ChainView, ChainManager};
use zeta_common::hash::Hash256;
use zeta_mempool::Mempool;
use zeta_miner::{
    block_template::TemplateTransaction,
    error::MinerError,
    miner::{BlockSubmitter, ChainProvider as MinerChainProvider, TransactionProvider},
};
use zeta_p2p::{
    error::P2PResult,
    message::{WireBlock, WireTransaction},
    peer::PeerInfo,
    relay::{ChainProvider as P2PChainProvider, MempoolProvider as P2PMempoolProvider},
    P2PService,
};
use zeta_rpc::{
    context::{
        ChainProvider as RpcChainProvider, MinerProvider as RpcMinerProvider,
        NodeProvider as RpcNodeProvider,
    },
    error::{Result as RpcResult, RpcError},
    types::{MiningInfo, NetworkInfo, NodeInfo, RpcBlock, RpcBlockHeader},
};

// Hash calculation
use blake3;

/// Wrapper to implement RPC NetworkProvider trait for P2PService.
pub struct PeerManagerWrapper {
    p2p: Arc<P2PService>,
}

impl PeerManagerWrapper {
    pub fn new(p2p: Arc<P2PService>) -> Self {
        Self { p2p }
    }
}

#[async_trait]
impl zeta_rpc::context::NetworkProvider for PeerManagerWrapper {
    async fn get_network_info(&self) -> RpcResult<NetworkInfo> {
        Ok(NetworkInfo {
            protocol: "zeta".to_string(),
            connections: self.p2p.peer_count(),
        })
    }

    async fn get_peer_info(&self) -> RpcResult<Vec<PeerInfo>> {
        // Return empty peer info for now - full implementation would query peer details
        Ok(Vec::new())
    }
}

/// Provides node-level information to the RPC layer.
pub struct NodeHandle {
    started_at: Instant,
    version: String,
    chain_view: Arc<dyn ChainView>,
}

impl NodeHandle {
    pub fn new(started_at: Instant, chain_view: Arc<dyn ChainView>) -> Self {
        Self {
            started_at,
            version: env!("CARGO_PKG_VERSION").to_string(),
            chain_view,
        }
    }
}

#[async_trait]
impl RpcNodeProvider for NodeHandle {
    async fn get_info(&self) -> RpcResult<NodeInfo> {
        let blocks = self
            .chain_view
            .best_height()
            .map(|height| height.as_u64())
            .unwrap_or(0);

        Ok(NodeInfo {
            version: self.version.clone(),
            protocol_version: 1,
            blocks,
        })
    }

    async fn uptime(&self) -> RpcResult<u64> {
        Ok(self.started_at.elapsed().as_secs())
    }

    async fn stop(&self) -> RpcResult<()> {
        warn!("RPC stop() called — send SIGTERM to the process for clean shutdown");
        Ok(())
    }
}

// ─── RPC: NoMinerProvider ─────────────────────────────────────────────────────

/// `MinerProvider` stub used when mining is disabled.
pub struct NoMinerProvider;

#[async_trait]
impl RpcMinerProvider for NoMinerProvider {
    async fn get_mining_info(&self) -> RpcResult<MiningInfo> {
        Ok(MiningInfo {
            hash_rate: 0,
            active: false,
        })
    }

    async fn submit_block(&self, _block: zeta_block::Block) -> RpcResult<()> {
        Err(RpcError::MethodNotFound("mining is disabled".into()))
    }
}

// ─── RPC: ChainViewWrapper ─────────────────────────────────────────────────────

/// Wrapper to implement RPC ChainProvider trait from ChainView.
pub struct ChainViewWrapper {
    chain_view: Arc<dyn ChainView>,
}

impl ChainViewWrapper {
    pub fn new(chain_view: Arc<dyn ChainView>) -> Self {
        Self { chain_view }
    }
}

#[async_trait]
impl RpcChainProvider for ChainViewWrapper {
    async fn get_block_count(&self) -> RpcResult<u64> {
        self.chain_view
            .best_height()
            .map(|height| height.as_u64())
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }

    async fn get_best_block_hash(&self) -> RpcResult<String> {
        self.chain_view
            .best_tip()
            .map(|hash| hash.to_hex())
            .map_err(|error| RpcError::ProviderError(error.to_string()))
    }

    async fn get_block_hash(&self, height: u64) -> RpcResult<String> {
        let hashes = self
            .chain_view
            .active_chain_hashes()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        hashes
            .get(height as usize)
            .map(|hash| hash.to_hex())
            .ok_or_else(|| RpcError::ProviderError("height out of range".into()))
    }

    async fn get_block(&self, hash: &str) -> RpcResult<RpcBlock> {
        let hash =
            Hash256::from_str(hash).map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let block = self
            .chain_view
            .block(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let height = self
            .chain_view
            .height(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let best_height = self
            .chain_view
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

    async fn get_block_header(&self, hash: &str) -> RpcResult<RpcBlockHeader> {
        let hash =
            Hash256::from_str(hash).map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let block = self
            .chain_view
            .block(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let height = self
            .chain_view
            .height(&hash)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?
            .as_u64();
        let best_height = self
            .chain_view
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

    async fn get_chain_tips(&self) -> RpcResult<Vec<String>> {
        let tips = self
            .chain_view
            .tips()
            .into_iter()
            .map(|hash| hash.to_hex())
            .collect();
        Ok(tips)
    }

    async fn get_difficulty(&self) -> RpcResult<u64> {
        let best_tip = self
            .chain_view
            .best_tip()
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        let block = self
            .chain_view
            .block(&best_tip)
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;
        Ok(block.header.difficulty_target as u64)
    }
}

// ─── RPC: MempoolWrapper ───────────────────────────────────────────────────────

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

    let hash_bytes = hasher.finalize();
    let mut txid_bytes = [0u8; 32];
    txid_bytes.copy_from_slice(hash_bytes.as_bytes());
    Hash256::from(txid_bytes)
}

/// Wrapper to adapt `Arc<Mempool>` to RPC trait objects.
/// This is needed because `Arc<Mempool>` doesn't coerce to `Arc<dyn Trait>` automatically.
pub struct MempoolWrapper {
    mempool: Arc<Mempool>,
    p2p: Option<Arc<P2PService>>,
}

impl MempoolWrapper {
    pub fn new(mempool: Arc<Mempool>, p2p: Option<Arc<P2PService>>) -> Self {
        Self { mempool, p2p }
    }
}

#[async_trait]
impl zeta_rpc::TransactionProvider for MempoolWrapper {
    async fn submit_transaction(&self, transaction: Transaction) -> RpcResult<String> {
        let txid = Arc::as_ref(&self.mempool)
            .submit_transaction(transaction.clone())
            .map_err(|error| RpcError::ProviderError(error.to_string()))?;

        if let Some(p2p) = &self.p2p {
            let wire_tx = WireTransaction::from(&transaction);
            if let Err(error) = p2p.broadcast_transaction(&wire_tx) {
                warn!("failed to broadcast submitted transaction: {}", error);
            }
        }

        Ok(txid.to_hex())
    }
}

#[async_trait]
impl zeta_rpc::MempoolProvider for MempoolWrapper {
    async fn get_raw_mempool(&self) -> RpcResult<Vec<String>> {
        let transactions = self.mempool.get_all();
        let txids = transactions
            .iter()
            .map(transaction_id)
            .map(|txid| txid.to_hex())
            .collect();
        Ok(txids)
    }

    async fn get_mempool_info(&self) -> RpcResult<zeta_rpc::types::MempoolInfo> {
        Ok(zeta_rpc::types::MempoolInfo {
            size: self.mempool.size(),
            memory_usage: self.mempool.memory_usage(),
        })
    }
}

// ─── P2P: ChainProvider ──────────────────────────────────────────────────────

/// Accepts blocks from P2P peers and forwards them to ChainManager.
#[allow(dead_code)]
pub struct P2PChainBridge {
    chain_manager: Arc<Mutex<ChainManager>>,
    mempool: Option<Arc<Mempool>>,
}

impl P2PChainBridge {
    pub fn new(chain_manager: Arc<Mutex<ChainManager>>, mempool: Option<Arc<Mempool>>) -> Self {
        Self {
            chain_manager,
            mempool,
        }
    }
}

impl P2PChainProvider for P2PChainBridge {
    fn accept_block(&self, block: WireBlock) -> P2PResult<()> {
        // Convert WireBlock -> zeta_chain::Block by creating a BlockHeader and
        // transaction id list. We cannot rely on From impl for Block.
        // Compute tx ids
        let tx_ids: Vec<Hash256> = block
            .transactions
            .iter()
            .map(|tx| transaction_id(&Transaction::from(tx.clone())))
            .collect();

        // Convert header fields
        let parent_hash = Hash256::from(block.header.prev_hash.0);

        // Build chain header. We avoid accessing ChainManager internals here and
        // set height/chain_id to defaults; ChainManager will accept or orphan
        // the block as appropriate.
        let chain_header = zeta_chain::BlockHeader {
            version: block.header.version,
            previous_hash: parent_hash,
            merkle_root: Hash256::from(block.header.merkle_root.0),
            timestamp: zeta_common::timestamp::Timestamp::from_secs(block.header.timestamp),
            difficulty_target: block.header.difficulty,
            nonce: block.header.nonce as u64,
            height: zeta_common::height::BlockHeight::new(0),
            chain_id: zeta_common::network::Network::Devnet,
            extra_data: Vec::new(),
        };

        let chain_block = zeta_chain::Block::new(chain_header, tx_ids.clone(), vec![])
            .map_err(|e| zeta_p2p::error::P2PError::InternalError(e.to_string()))?;
        let chain_block = Arc::new(chain_block);
        let total_work = chain_block.header.difficulty_target as u128;

        // Acquire lock on ChainManager to persist transaction bodies before
        // submitting the block so the BlockConnector can load them.
        let mut cm = self
            .chain_manager
            .lock()
            .map_err(|e| zeta_p2p::error::P2PError::InternalError(e.to_string()))?;

        // If block already known, skip
        let block_hash = chain_block.block_hash();
        match cm.is_known_block(&block_hash) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) => tracing::warn!("P2PChainBridge: failed to query known block: {}", e),
        }

        // Persist full transaction bodies into the chain manager's repository
        let tx_pairs: Vec<(zeta_common::types::TransactionId, zeta_block::Transaction)> = block
            .transactions
            .iter()
            .map(|tx| {
                (
                    transaction_id(&Transaction::from(tx.clone())),
                    Transaction::from(tx.clone()),
                )
            })
            .collect();

        if let Err(e) = cm.persist_transactions(tx_pairs) {
            tracing::warn!("failed to persist transactions from peer block: {}", e);
        }

        let result = cm.submit_block(chain_block, total_work);

        if result.is_ok() {
            if let Some(mempool) = &self.mempool {
                for txid in tx_ids {
                    let _ = mempool.remove_transaction(&txid);
                }
            }
        }

        result.map_err(|e| zeta_p2p::error::P2PError::InternalError(e.to_string()))
    }
}

// ─── P2P: MempoolProvider ────────────────────────────────────────────────────

/// Accepts transactions from P2P peers and forwards them to the Mempool.
#[allow(dead_code)]
pub struct P2PMempoolBridge {
    mempool: Arc<Mempool>,
}

impl P2PMempoolBridge {
    pub fn new(mempool: Arc<Mempool>) -> Self {
        Self { mempool }
    }
}

impl P2PMempoolProvider for P2PMempoolBridge {
    fn accept_transaction(&self, transaction: WireTransaction) -> P2PResult<()> {
        let tx: Transaction = transaction.into();
        self.mempool
            .submit_transaction(tx)
            .map(|_| ())
            .map_err(|e| zeta_p2p::error::P2PError::InternalError(e.to_string()))
    }
}

// ─── Miner: TransactionProvider ──────────────────────────────────────────────

/// Provides candidate transactions from the Mempool to the miner.
pub struct MinerTxProvider {
    mempool: Arc<Mempool>,
}

impl MinerTxProvider {
    pub fn new(mempool: Arc<Mempool>) -> Self {
        Self { mempool }
    }
}

impl TransactionProvider for MinerTxProvider {
    fn candidate_transactions(&self) -> Vec<TemplateTransaction> {
        match self.mempool.package_for_mining() {
            Ok(txs) => txs
                .into_iter()
                .map(|tx| {
                    // Calculate txid using blake3 (same as mempool does)
                    let mut hasher = blake3::Hasher::new();
                    hasher.update(&tx.version.to_be_bytes());
                    hasher.update(&tx.lock_time.to_be_bytes());
                    hasher.update(&tx.nonce.to_be_bytes());
                    hasher.update(&tx.signature);
                    hasher.update(&(tx.inputs.len() as u32).to_be_bytes());
                    for input in &tx.inputs {
                        hasher.update(input.prev_tx_hash.as_bytes());
                        hasher.update(&input.prev_output_index.to_be_bytes());
                        hasher.update(&(input.script.len() as u32).to_be_bytes());
                        hasher.update(&input.script);
                    }
                    hasher.update(&(tx.outputs.len() as u32).to_be_bytes());
                    for output in &tx.outputs {
                        hasher.update(&output.value.to_be_bytes());
                        hasher.update(output.recipient.as_bytes());
                        hasher.update(&(output.script.len() as u32).to_be_bytes());
                        hasher.update(&output.script);
                    }

                    let hash_bytes = hasher.finalize();
                    let mut txid_bytes = [0u8; 32];
                    txid_bytes.copy_from_slice(hash_bytes.as_bytes());
                    let txid = Hash256::from(txid_bytes);

                    let size = 200; // Estimated size - actual implementation would calculate this
                    let weight = 400; // Estimated weight - actual implementation would calculate this
                    let sigops = TemplateTransaction::estimate_sigops(&tx);

                    TemplateTransaction::new(
                        txid,
                        tx,
                        0, // fee
                        0, // fee_rate
                        size,
                        weight,
                        sigops,
                        Default::default(), // parents
                    )
                })
                .collect(),
            Err(e) => {
                warn!("Miner: failed to get transactions from mempool: {}", e);
                Vec::new()
            }
        }
    }
}

// ─── Miner: ChainProvider ────────────────────────────────────────────────────

/// Provides chain metadata to the miner via ChainView.
pub struct MinerChainBridge {
    chain_view: Arc<dyn ChainView>,
}

impl MinerChainBridge {
    pub fn new(chain_view: Arc<dyn ChainView>) -> Self {
        Self { chain_view }
    }
}

impl MinerChainProvider for MinerChainBridge {
    fn best_tip(&self) -> Result<Hash256, MinerError> {
        self.chain_view
            .best_tip()
            .map_err(|e| MinerError::TemplateCreationFailed(format!("chain error: {}", e)))
    }

    fn best_height(&self) -> Result<u64, MinerError> {
        self.chain_view
            .best_height()
            .map(|h| h.as_u64())
            .map_err(|e| MinerError::TemplateCreationFailed(format!("chain error: {}", e)))
    }

    fn next_difficulty_bits(&self) -> Result<u32, MinerError> {
        // Simplified fixed difficulty — a real implementation would derive this
        // from the chain's difficulty adjustment algorithm.
        Ok(0x1f00_ffff)
    }
}

// ─── Miner: BlockSubmitter ───────────────────────────────────────────────────

/// Submits mined blocks from the miner back to the ChainManager.
pub struct MinerBlockSubmitter {
    chain_manager: Arc<Mutex<ChainManager>>,
    chain_view: Arc<dyn ChainView>,
    mempool: Option<Arc<Mempool>>,
    p2p: Option<Arc<P2PService>>,
}

impl MinerBlockSubmitter {
    pub fn new(
        chain_manager: Arc<Mutex<ChainManager>>,
        chain_view: Arc<dyn ChainView>,
        mempool: Option<Arc<Mempool>>,
        p2p: Option<Arc<P2PService>>,
    ) -> Self {
        Self {
            chain_manager,
            chain_view,
            mempool,
            p2p,
        }
    }
}

impl BlockSubmitter for MinerBlockSubmitter {
    fn submit_block(&self, block: MinerBlock) -> Result<(), MinerError> {
        let tx_ids: Vec<Hash256> = block.transactions.iter().map(transaction_id).collect();

        let parent_hash = block.header.prev_hash;
        let parent_height = self
            .chain_view
            .height(&parent_hash)
            .map_err(|e| MinerError::BlockSubmissionFailed(e.to_string()))?;
        let parent_block = self
            .chain_view
            .block(&parent_hash)
            .map_err(|e| MinerError::BlockSubmissionFailed(e.to_string()))?;

        let chain_header = zeta_chain::BlockHeader {
            version: block.header.version,
            previous_hash: parent_hash,
            merkle_root: block.header.merkle_root,
            timestamp: block.header.timestamp,
            difficulty_target: block.header.difficulty,
            nonce: block.header.nonce as u64,
            height: zeta_common::height::BlockHeight::new(parent_height.as_u64() + 1),
            chain_id: parent_block.header.chain_id,
            extra_data: Vec::new(),
        };

        let chain_block = zeta_chain::Block::new(chain_header, tx_ids.clone(), vec![])
            .map_err(|e| MinerError::BlockSubmissionFailed(format!("block creation: {}", e)))?;
        let chain_block = Arc::new(chain_block);
        let total_work = block.header.difficulty as u128;

        tracing::info!(
            "miner submitting block -> parent={}, parent_height={} (total_txs={})",
            parent_hash.to_hex(),
            parent_height.as_u64(),
            block.transactions.len()
        );

        // Persist full transaction bodies into ChainManager's repository so the
        // BlockConnector can load them when connecting the block.
        let tx_pairs: Vec<(zeta_common::types::TransactionId, zeta_block::Transaction)> = block
            .transactions
            .iter()
            .map(|tx| (transaction_id(tx), tx.clone()))
            .collect();

        // Acquire lock and persist transactions prior to submission
        let mut cm = self
            .chain_manager
            .lock()
            .map_err(|e| MinerError::BlockSubmissionFailed(format!("chain manager lock: {}", e)))?;

        // If the chain manager already knows this block, avoid duplicate submission.
        let chain_block_hash = chain_block.block_hash();
        match cm.is_known_block(&chain_block_hash) {
            Ok(true) => {
                tracing::info!(
                    "miner submit: block already known to ChainManager: {}",
                    chain_block_hash.to_hex()
                );
                return Ok(());
            }
            Ok(false) => { /* proceed */ }
            Err(e) => tracing::warn!("failed to query ChainManager for known block: {}", e),
        }

        if let Err(e) = cm.persist_transactions(tx_pairs) {
            tracing::warn!("failed to persist mined block transactions: {}", e);
        }

        let result = cm.submit_block(chain_block, total_work);

        match &result {
            Ok(_) => tracing::info!(
                "mined block accepted by ChainManager: {}",
                block.header.merkle_root.to_hex()
            ),
            Err(err) => tracing::warn!("mined block rejected by ChainManager: {}", err),
        }

        if result.is_ok() {
            if let Some(mempool) = &self.mempool {
                for txid in tx_ids {
                    let _ = mempool.remove_transaction(&txid);
                }
            }
            if let Some(p2p) = &self.p2p {
                let wire_block = WireBlock::from(&block);
                if let Err(error) = p2p.broadcast_block(&wire_block) {
                    warn!("failed to broadcast mined block: {}", error);
                }
            }
        }

        result.map_err(|e| MinerError::BlockSubmissionFailed(e.to_string()))
    }
}
