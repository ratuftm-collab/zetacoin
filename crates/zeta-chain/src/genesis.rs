//! Genesis block builder for Zeta Chain.
//!
//! Provides a configurable builder for creating the genesis block. The
//! builder produces a fully-validated Block instance using provided
//! configuration parameters. All fields are explicit and deterministic so
//! genesis can be reproduced from configuration.

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::network::Network;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::types::TransactionId;

use crate::header::BlockHeader;
use crate::Block;
use zeta_merkle::merkle_root;

/// Configuration for genesis block construction.
#[derive(Clone, Debug)]
pub struct GenesisConfig {
    /// Protocol version for the genesis header.
    pub version: u32,
    /// Timestamp to place in the genesis header.
    pub timestamp: Timestamp,
    /// Difficulty target for genesis header.
    pub difficulty_target: u32,
    /// Nonce for genesis header.
    pub nonce: u64,
    /// Chain identifier.
    pub chain_id: Network,
    /// Extra data to embed in the header.
    pub extra_data: Vec<u8>,
    /// Initial transactions (represented by their TransactionId hashes).
    pub initial_txs: Vec<TransactionId>,
    /// Optional metadata attached to the genesis block.
    pub metadata: Vec<u8>,
}

impl Default for GenesisConfig {
    fn default() -> Self {
        GenesisConfig {
            version: 1,
            timestamp: Timestamp::from_secs(0),
            difficulty_target: 1,
            nonce: 0,
            chain_id: Network::Devnet,
            extra_data: Vec::new(),
            initial_txs: Vec::new(),
            metadata: Vec::new(),
        }
    }
}

/// Builder used to construct a genesis block from a GenesisConfig.
pub struct GenesisBuilder {
    config: GenesisConfig,
}

impl GenesisBuilder {
    /// Create a new builder with the provided configuration.
    pub fn new(cfg: GenesisConfig) -> Self {
        GenesisBuilder { config: cfg }
    }

    /// Build the genesis block. This enforces that the resulting block has
    /// height 0 and previous_hash set to all zero bytes.
    pub fn build(self) -> Result<Block> {
        // previous hash = zeros
        let prev = Hash256::from([0u8; 32]);
        // compute merkle root from initial_txs
        let merkle = merkle_root(&self.config.initial_txs)?;
        // construct header
        let header = BlockHeader::new(
            self.config.version,
            prev,
            merkle,
            self.config.timestamp,
            self.config.difficulty_target,
            self.config.nonce,
            BlockHeight::new(0),
            self.config.chain_id,
            self.config.extra_data,
        )?;
        // build block using Block::genesis which enforces genesis invariants
        let blk = Block::genesis(header, self.config.initial_txs, self.config.metadata)?;
        Ok(blk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn default_genesis_builds() {
        let cfg = GenesisConfig::default();
        let b = GenesisBuilder::new(cfg).build().unwrap();
        assert!(b.is_genesis());
        assert_eq!(b.header.height.as_u64(), 0);
    }

    #[test]
    fn genesis_with_txs_and_metadata() {
        let tx1 = Hash256::from([1u8; 32]);
        let tx2 = Hash256::from([2u8; 32]);
        let cfg = GenesisConfig {
            chain_id: zeta_common::network::Network::Mainnet,
            timestamp: Timestamp::from_secs(1_600_000_000),
            initial_txs: vec![tx1, tx2],
            metadata: b"genesis-meta".to_vec(),
            ..Default::default()
        };
        let blk = GenesisBuilder::new(cfg).build().unwrap();
        assert!(blk.is_genesis());
        assert_eq!(blk.txs.len(), 2);
        assert_eq!(blk.metadata, b"genesis-meta".to_vec());
    }

    #[test]
    fn genesis_invalid_extra_too_large() {
        use crate::header::MAX_EXTRA_DATA;
        let cfg = GenesisConfig {
            extra_data: vec![0u8; MAX_EXTRA_DATA + 1],
            ..Default::default()
        };
        let res = GenesisBuilder::new(cfg).build();
        assert!(res.is_err());
    }
}
