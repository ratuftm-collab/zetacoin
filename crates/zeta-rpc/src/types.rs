use std::str::FromStr;

use serde::{Deserialize, Serialize};
use zeta_block::{block::BlockHeader as ZetaBlockHeader, Block as ZetaBlock, Transaction};
use zeta_chain::block::Block as ChainBlock;
use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::network::Network;
use zeta_common::types::Timestamp;

use crate::error::{Result, RpcError};

/// Transaction metadata returned by JSON-RPC.
#[derive(Clone, Debug, Serialize)]
pub struct RpcTransaction {
    pub txid: String,
    pub version: u32,
    pub inputs: Vec<RpcTransactionInput>,
    pub outputs: Vec<RpcTransactionOutput>,
    pub lock_time: u32,
    pub nonce: u64,
    pub signature: String,
}

/// Transaction input used by RPC serialization.
#[derive(Clone, Debug, Serialize)]
pub struct RpcTransactionInput {
    pub prev_tx_hash: String,
    pub prev_output_index: u32,
    pub script: String,
}

/// Transaction output used by RPC serialization.
#[derive(Clone, Debug, Serialize)]
pub struct RpcTransactionOutput {
    pub value: u64,
    pub recipient: String,
    pub script: String,
}

/// Block metadata returned by JSON-RPC.
#[derive(Clone, Debug, Serialize)]
pub struct RpcBlock {
    pub hash: String,
    pub confirmations: u64,
    pub height: u64,
    pub version: u32,
    pub previousblockhash: String,
    pub merkleroot: String,
    pub time: u64,
    pub difficulty: u32,
    pub nonce: u32,
    pub tx: Vec<String>,
}

/// Block header metadata returned by JSON-RPC.
#[derive(Clone, Debug, Serialize)]
pub struct RpcBlockHeader {
    pub hash: String,
    pub confirmations: u64,
    pub height: u64,
    pub version: u32,
    pub previousblockhash: String,
    pub merkleroot: String,
    pub time: u64,
    pub difficulty: u32,
    pub nonce: u32,
}

impl RpcBlock {
    /// Create an RPC block representation from a chain block.
    pub fn from_chain_block(
        block: &ChainBlock,
        hash: &Hash256,
        height: u64,
        confirmations: u64,
    ) -> Self {
        Self {
            hash: hash.to_hex(),
            confirmations,
            height,
            version: block.header.version,
            previousblockhash: block.header.previous_hash.to_hex(),
            merkleroot: block.header.merkle_root.to_hex(),
            time: block.header.timestamp.as_secs(),
            difficulty: block.header.difficulty_target,
            nonce: block.header.nonce as u32,
            tx: block.txs.iter().map(|txid| txid.to_hex()).collect(),
        }
    }
}

/// Node information returned by RPC.
#[derive(Clone, Debug, Serialize)]
pub struct NodeInfo {
    pub version: String,
    pub protocol_version: u32,
    pub blocks: u64,
}

/// Mempool information returned by RPC.
#[derive(Clone, Debug)]
pub struct MempoolInfo {
    pub size: usize,
    pub memory_usage: usize,
}

/// Mining information returned by RPC.
#[derive(Clone, Debug)]
pub struct MiningInfo {
    pub hash_rate: u64,
    pub active: bool,
}

/// Network information returned by RPC.
#[derive(Clone, Debug)]
pub struct NetworkInfo {
    pub protocol: String,
    pub connections: usize,
}

/// Raw transaction wire format for RPC submission.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RawTransaction {
    pub version: u32,
    pub inputs: Vec<RawTransactionInput>,
    pub outputs: Vec<RawTransactionOutput>,
    pub lock_time: u32,
    pub nonce: u64,
    pub signature: String,
}

/// Raw transaction input metadata.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RawTransactionInput {
    pub prev_tx_hash: String,
    pub prev_output_index: u32,
    pub script: String,
}

/// Raw transaction output metadata.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RawTransactionOutput {
    pub value: u64,
    pub recipient: String,
    pub script: String,
}

/// Raw block wire format for RPC submission.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RawBlock {
    pub header: RawBlockHeader,
    pub transactions: Vec<RawTransaction>,
}

/// Raw block header metadata.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RawBlockHeader {
    pub version: u32,
    pub prev_hash: String,
    pub merkle_root: String,
    pub timestamp: u64,
    pub difficulty: u32,
    pub nonce: u64,
    #[serde(default)]
    pub height: Option<u64>,
    #[serde(default)]
    pub chain_id: Option<String>,
    #[serde(default)]
    pub extra_data: Option<Vec<u8>>,
}

impl RawTransaction {
    /// Convert a raw transaction into a typed `Transaction`.
    pub fn into_transaction(self) -> Result<Transaction> {
        let signature = hex::decode(&self.signature)
            .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let inputs = self
            .inputs
            .into_iter()
            .map(|input| {
                let prev_tx_hash = Hash256::from_str(&input.prev_tx_hash)
                    .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
                let script = hex::decode(&input.script)
                    .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
                Ok(zeta_block::transaction::TransactionInput {
                    prev_tx_hash,
                    prev_output_index: input.prev_output_index,
                    script,
                })
            })
            .collect::<std::result::Result<Vec<_>, RpcError>>()?;

        let outputs = self
            .outputs
            .into_iter()
            .map(|output| {
                let recipient = Hash256::from_str(&output.recipient)
                    .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
                let script = hex::decode(&output.script)
                    .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
                Ok(zeta_block::transaction::TransactionOutput {
                    value: output.value,
                    recipient,
                    script,
                })
            })
            .collect::<std::result::Result<Vec<_>, RpcError>>()?;

        Ok(Transaction {
            version: self.version,
            inputs,
            outputs,
            lock_time: self.lock_time,
            nonce: self.nonce,
            signature,
        })
    }
}

impl RawBlock {
    /// Convert a raw block into a typed `ZetaBlock`.
    pub fn into_block(self) -> Result<ZetaBlock> {
        let prev_hash = Hash256::from_str(&self.header.prev_hash)
            .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        let merkle_root = Hash256::from_str(&self.header.merkle_root)
            .map_err(|error| RpcError::InvalidParams(error.to_string()))?;

        let timestamp = Timestamp::from_secs(self.header.timestamp);
        let _height = BlockHeight::new(self.header.height.unwrap_or_default());
        let _chain_id = match self.header.chain_id.as_deref() {
            Some("mainnet") => Network::Mainnet,
            Some("testnet") => Network::Testnet,
            _ => Network::Devnet,
        };
        let _extra_data = self.header.extra_data.unwrap_or_default();

        let header = ZetaBlockHeader {
            version: self.header.version,
            prev_hash,
            merkle_root,
            timestamp,
            difficulty: self.header.difficulty,
            nonce: self.header.nonce as u32,
        };

        let transactions = self
            .transactions
            .into_iter()
            .map(RawTransaction::into_transaction)
            .collect::<Result<Vec<_>>>()?;

        Ok(ZetaBlock {
            header,
            transactions,
        })
    }
}
