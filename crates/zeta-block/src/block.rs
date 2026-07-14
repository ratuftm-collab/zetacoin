//! Block structures

use serde::{Deserialize, Serialize};
use zeta_common::types::{Hash256, Timestamp};

/// Block header
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockHeader {
    pub version: u32,
    pub prev_hash: Hash256,
    pub merkle_root: Hash256,
    pub timestamp: Timestamp,
    pub difficulty: u32,
    pub nonce: u32,
}

/// Complete block
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub header: BlockHeader,
    pub transactions: Vec<super::transaction::Transaction>,
}

impl Block {
    /// Create a new block
    pub fn new(header: BlockHeader, transactions: Vec<super::transaction::Transaction>) -> Self {
        Self { header, transactions }
    }
}
