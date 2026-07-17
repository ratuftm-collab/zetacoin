use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

use zeta_block::{block::BlockHeader, Block, Transaction, TransactionInput, TransactionOutput};
use zeta_common::hash::Hash256;

use crate::types::ServiceFlags;

/// Typed wire representation of a 256-bit hash.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct WireHash(pub [u8; 32]);

impl From<Hash256> for WireHash {
    fn from(hash: Hash256) -> Self {
        Self(*hash.as_bytes())
    }
}

impl From<WireHash> for Hash256 {
    fn from(hash: WireHash) -> Self {
        Hash256::from(hash.0)
    }
}

/// Inventory payload type.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum InventoryType {
    Transaction,
    Block,
    CompactBlock,
}

/// Inventory item descriptor.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct InventoryVector {
    pub inv_type: InventoryType,
    pub hash: WireHash,
}

/// Version handshake message.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct VersionMessage {
    pub protocol_version: u32,
    pub network_magic: u32,
    pub chain_id: u8,
    pub services: ServiceFlags,
    pub user_agent: String,
    pub timestamp: u64,
    pub genesis_hash: WireHash,
    pub nonce: u64,
}

/// Ping request payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PingMessage {
    pub nonce: u64,
    pub timestamp: u64,
}

/// Pong response payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PongMessage {
    pub nonce: u64,
    pub timestamp: u64,
}

/// Address advertisement payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AddrMessage {
    pub addresses: Vec<SocketAddr>,
}

/// Headers request payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GetHeadersMessage {
    pub locator_hashes: Vec<WireHash>,
    pub stop_hash: Option<WireHash>,
}

/// Reject message payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RejectMessage {
    pub message: String,
    pub code: u8,
    pub reason: String,
}

/// Fee filter message payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FeeFilterMessage {
    pub min_fee_per_kb: u64,
}

/// Compact block placeholder message payload.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CompactBlockMessage {
    pub header: WireBlockHeader,
    pub short_transaction_ids: Vec<u64>,
}

/// Wire representation of a transaction input.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WireTransactionInput {
    pub prev_tx_hash: WireHash,
    pub prev_output_index: u32,
    pub script: Vec<u8>,
}

/// Wire representation of a transaction output.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WireTransactionOutput {
    pub value: u64,
    pub recipient: WireHash,
    pub script: Vec<u8>,
}

/// Wire representation of a transaction.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WireTransaction {
    pub version: u32,
    pub inputs: Vec<WireTransactionInput>,
    pub outputs: Vec<WireTransactionOutput>,
    pub lock_time: u32,
    pub nonce: u64,
    pub signature: Vec<u8>,
}

impl From<&TransactionInput> for WireTransactionInput {
    fn from(input: &TransactionInput) -> Self {
        Self {
            prev_tx_hash: WireHash::from(input.prev_tx_hash),
            prev_output_index: input.prev_output_index,
            script: input.script.clone(),
        }
    }
}

impl From<WireTransactionInput> for TransactionInput {
    fn from(input: WireTransactionInput) -> Self {
        Self {
            prev_tx_hash: Hash256::from(input.prev_tx_hash.0),
            prev_output_index: input.prev_output_index,
            script: input.script,
        }
    }
}

impl From<&TransactionOutput> for WireTransactionOutput {
    fn from(output: &TransactionOutput) -> Self {
        Self {
            value: output.value,
            recipient: WireHash::from(output.recipient),
            script: output.script.clone(),
        }
    }
}

impl From<WireTransactionOutput> for TransactionOutput {
    fn from(output: WireTransactionOutput) -> Self {
        Self {
            value: output.value,
            recipient: Hash256::from(output.recipient.0),
            script: output.script,
        }
    }
}

impl From<&Transaction> for WireTransaction {
    fn from(transaction: &Transaction) -> Self {
        Self {
            version: transaction.version,
            inputs: transaction
                .inputs
                .iter()
                .map(WireTransactionInput::from)
                .collect(),
            outputs: transaction
                .outputs
                .iter()
                .map(WireTransactionOutput::from)
                .collect(),
            lock_time: transaction.lock_time,
            nonce: transaction.nonce,
            signature: transaction.signature.clone(),
        }
    }
}

impl From<WireTransaction> for Transaction {
    fn from(transaction: WireTransaction) -> Self {
        Self {
            version: transaction.version,
            inputs: transaction
                .inputs
                .into_iter()
                .map(TransactionInput::from)
                .collect(),
            outputs: transaction
                .outputs
                .into_iter()
                .map(TransactionOutput::from)
                .collect(),
            lock_time: transaction.lock_time,
            nonce: transaction.nonce,
            signature: transaction.signature,
        }
    }
}

/// Wire representation of a block header.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WireBlockHeader {
    pub version: u32,
    pub prev_hash: WireHash,
    pub merkle_root: WireHash,
    pub timestamp: u64,
    pub difficulty: u32,
    pub nonce: u32,
}

impl From<&BlockHeader> for WireBlockHeader {
    fn from(header: &BlockHeader) -> Self {
        Self {
            version: header.version,
            prev_hash: WireHash::from(header.prev_hash),
            merkle_root: WireHash::from(header.merkle_root),
            timestamp: header.timestamp.as_secs(),
            difficulty: header.difficulty,
            nonce: header.nonce,
        }
    }
}

impl From<WireBlockHeader> for BlockHeader {
    fn from(header: WireBlockHeader) -> Self {
        BlockHeader {
            version: header.version,
            prev_hash: Hash256::from(header.prev_hash.0),
            merkle_root: Hash256::from(header.merkle_root.0),
            timestamp: zeta_common::timestamp::Timestamp::from_secs(header.timestamp),
            difficulty: header.difficulty,
            nonce: header.nonce,
        }
    }
}

/// Wire representation of a block.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WireBlock {
    pub header: WireBlockHeader,
    pub transactions: Vec<WireTransaction>,
}

impl From<&Block> for WireBlock {
    fn from(block: &Block) -> Self {
        Self {
            header: WireBlockHeader::from(&block.header),
            transactions: block
                .transactions
                .iter()
                .map(WireTransaction::from)
                .collect(),
        }
    }
}

impl From<WireBlock> for Block {
    fn from(block: WireBlock) -> Self {
        Self {
            header: BlockHeader::from(block.header),
            transactions: block
                .transactions
                .into_iter()
                .map(Transaction::from)
                .collect(),
        }
    }
}

/// Network envelope carrying wire messages.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct NetworkEnvelope {
    pub magic: u32,
    pub payload: P2PMessage,
}

/// Core P2P message set.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum P2PMessage {
    Version(VersionMessage),
    VerAck,
    Ping(PingMessage),
    Pong(PongMessage),
    Addr(AddrMessage),
    GetAddr,
    Inv(Vec<InventoryVector>),
    GetData(Vec<InventoryVector>),
    Headers(Vec<WireBlockHeader>),
    GetHeaders(GetHeadersMessage),
    Block(WireBlock),
    Tx(WireTransaction),
    Reject(RejectMessage),
    NotFound(Vec<InventoryVector>),
    SendHeaders,
    FeeFilter(FeeFilterMessage),
    CompactBlock(CompactBlockMessage),
}
