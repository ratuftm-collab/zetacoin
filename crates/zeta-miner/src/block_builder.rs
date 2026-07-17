use std::sync::Arc;

use zeta_block::block::BlockHeader;
use zeta_block::Block;
use zeta_common::types::Timestamp;

use crate::block_template::BlockTemplate;
use crate::coinbase::CoinbaseBuilder;
use crate::error::MinerError;
use crate::reward::RewardCalculator;

/// Builder responsible for assembling a valid block from a template.
pub struct BlockBuilder {
    template: BlockTemplate,
    reward_calculator: Arc<RewardCalculator>,
    coinbase_builder: Arc<CoinbaseBuilder>,
    block_version: u32,
}

impl BlockBuilder {
    /// Create a new block builder instance.
    pub fn new(
        template: BlockTemplate,
        reward_calculator: Arc<RewardCalculator>,
        coinbase_builder: Arc<CoinbaseBuilder>,
        block_version: u32,
    ) -> Self {
        Self {
            template,
            reward_calculator,
            coinbase_builder,
            block_version,
        }
    }

    /// Build the final block given the current chain height.
    pub fn build(&self, height: u64) -> Result<Block, MinerError> {
        self.build_with_extra_nonce(height, self.template.timestamp, 0)
    }

    /// Build a block using a custom extra nonce and timestamp.
    pub fn build_with_extra_nonce(
        &self,
        height: u64,
        timestamp: Timestamp,
        extra_nonce: u32,
    ) -> Result<Block, MinerError> {
        let reward = self.reward_calculator.reward(height);
        let fees = self.template.metadata.total_fees;
        let (coinbase_transaction, _metadata) = self
            .coinbase_builder
            .build_coinbase_with_extra_nonce(height, reward, fees, extra_nonce);

        let mut transactions = Vec::with_capacity(self.template.transactions.len() + 1);
        transactions.push(coinbase_transaction);
        transactions.extend(
            self.template
                .transactions
                .iter()
                .map(|candidate| candidate.transaction.clone()),
        );

        let merkle_root = crate::merkle::MerkleTree::from_transactions(&transactions).root();
        let header = BlockHeader {
            version: self.block_version,
            prev_hash: self.template.prev_hash,
            merkle_root,
            timestamp,
            difficulty: self.template.difficulty_bits,
            nonce: 0,
        };

        let block = Block::new(header, transactions);
        self.validate(&block)?;
        Ok(block)
    }

    fn validate(&self, block: &Block) -> Result<(), MinerError> {
        if block.transactions.is_empty() {
            return Err(MinerError::InvalidBlock(
                "block must contain at least one transaction".into(),
            ));
        }

        let merkle_root = crate::merkle::MerkleTree::from_transactions(&block.transactions).root();
        if block.header.merkle_root != merkle_root {
            return Err(MinerError::InvalidBlock("merkle root mismatch".into()));
        }

        if block.transactions.len() > self.template.transactions.len() + 1 {
            return Err(MinerError::InvalidBlock(
                "unexpected transaction count".into(),
            ));
        }

        Ok(())
    }
}
