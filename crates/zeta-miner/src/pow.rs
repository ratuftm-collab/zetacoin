use std::fmt;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use zeta_block::{block::BlockHeader, Block};
use zeta_common::hash::Hash256;
use zeta_crypto::hash::Hash as BlakeHash;

use crate::block_builder::BlockBuilder;
use crate::block_template::BlockTemplate;
use crate::coinbase::CoinbaseBuilder;
use crate::difficulty::CompactTarget;
use crate::error::MinerError;
use crate::reward::RewardCalculator;

/// Proof-of-work hash engine.
pub struct HashEngine;

impl HashEngine {
    /// Hash a block header into a 256-bit digest.
    pub fn hash_header(header: &BlockHeader) -> Hash256 {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&header.version.to_be_bytes());
        buffer.extend_from_slice(header.prev_hash.as_bytes());
        buffer.extend_from_slice(header.merkle_root.as_bytes());
        buffer.extend_from_slice(&header.timestamp.as_secs().to_be_bytes());
        buffer.extend_from_slice(&header.difficulty.to_be_bytes());
        buffer.extend_from_slice(&header.nonce.to_be_bytes());
        BlakeHash::digest(&buffer).to_zeta_hash()
    }
}

/// Immutable mining job produced from a block template.
#[derive(Clone, Debug)]
pub struct MiningJob {
    pub template: BlockTemplate,
    pub extra_nonce: u32,
    pub base_block: Block,
}

impl MiningJob {
    /// Create a new mining job using the provided template.
    pub fn new(
        template: BlockTemplate,
        reward_calculator: Arc<RewardCalculator>,
        coinbase_builder: Arc<CoinbaseBuilder>,
        block_version: u32,
        extra_nonce: u32,
    ) -> Result<Self, MinerError> {
        let block_builder = BlockBuilder::new(
            template.clone(),
            reward_calculator,
            coinbase_builder,
            block_version,
        );
        let base_block = block_builder.build_with_extra_nonce(
            template.height,
            template.timestamp,
            extra_nonce,
        )?;
        Ok(Self {
            template,
            extra_nonce,
            base_block,
        })
    }

    /// Build a candidate block using a new nonce and timestamp.
    pub fn build_candidate_block(
        &self,
        nonce: u32,
        timestamp: zeta_common::types::Timestamp,
    ) -> Block {
        let mut block = self.base_block.clone();
        block.header.timestamp = timestamp;
        block.header.nonce = nonce;
        block
    }

    /// Build the candidate header for hashing.
    pub fn header(&self, nonce: u32, timestamp: zeta_common::types::Timestamp) -> BlockHeader {
        let mut header = self.base_block.header.clone();
        header.timestamp = timestamp;
        header.nonce = nonce;
        header
    }
}

/// Signal that can stop mining workers atomically.
#[derive(Clone)]
pub struct StopSignal(Arc<AtomicBool>);

impl StopSignal {
    /// Create a new stop signal.
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// Request that workers stop or pause.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Return true if stop has been requested.
    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Reset the stop signal to allow workers to resume.
    pub fn reset(&self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

impl Default for StopSignal {
    fn default() -> Self {
        Self::new()
    }
}

/// A validated mining result.
#[derive(Clone, Debug)]
pub struct MiningResult {
    /// The block discovered by mining.
    pub block: zeta_block::Block,
    /// The computed header hash.
    pub hash: Hash256,
    /// The nonce that produced the result.
    pub nonce: u32,
}

/// Proof-of-work hardware abstraction.
pub struct ProofOfWork;

impl ProofOfWork {
    /// Verify that a hash satisfies the compact target.
    pub fn verify(hash: &Hash256, target_bits: u32) -> bool {
        CompactTarget(target_bits).is_valid_hash(hash)
    }

    /// Compute the expected target for the provided compact bits.
    pub fn target(bits: u32) -> [u8; 32] {
        CompactTarget(bits).to_target()
    }
}

impl fmt::Display for StopSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StopSignal(stopped={})", self.is_stopped())
    }
}
