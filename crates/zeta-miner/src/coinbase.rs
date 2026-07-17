use zeta_block::{Transaction, TransactionInput, TransactionOutput};
use zeta_common::hash::Hash256;
use zeta_common::types::TransactionId;

/// Coinbase transaction metadata.
#[derive(Clone, Debug)]
pub struct CoinbaseMetadata {
    /// Block height used in the coinbase payload.
    pub height: u64,
    /// Reward allocated to the miner.
    pub reward: u64,
    /// Fees collected in the block.
    pub fees: u64,
    /// Total payout value.
    pub payout: u64,
}

/// Covid transaction builder for generating the coinbase transaction.
pub struct CoinbaseBuilder {
    /// Recipient of the coinbase output.
    pub recipient: Hash256,
    /// Optional commitment or extra payload for the coinbase script.
    pub commitment_script: Vec<u8>,
}

impl CoinbaseBuilder {
    /// Create a new coinbase builder.
    pub fn new(recipient: Hash256, commitment_script: Vec<u8>) -> Self {
        Self {
            recipient,
            commitment_script,
        }
    }

    /// Build the coinbase transaction for the provided block height, reward, and fees.
    pub fn build_coinbase(
        &self,
        height: u64,
        reward: u64,
        fees: u64,
    ) -> (Transaction, CoinbaseMetadata) {
        self.build_coinbase_with_extra_nonce(height, reward, fees, 0)
    }

    /// Build the coinbase transaction with an extra nonce field for mining.
    pub fn build_coinbase_with_extra_nonce(
        &self,
        height: u64,
        reward: u64,
        fees: u64,
        extra_nonce: u32,
    ) -> (Transaction, CoinbaseMetadata) {
        let payout = reward.saturating_add(fees);
        let mut script = self.commitment_script.clone();
        script.extend_from_slice(&height.to_be_bytes());
        script.extend_from_slice(&extra_nonce.to_be_bytes());

        let input = TransactionInput {
            prev_tx_hash: Hash256::from([0u8; 32]),
            prev_output_index: u32::MAX,
            script,
        };

        let output = TransactionOutput {
            value: payout,
            recipient: self.recipient,
            script: vec![0x51],
        };

        let transaction = Transaction {
            version: 1,
            inputs: vec![input],
            outputs: vec![output],
            lock_time: 0,
            nonce: 0,
            signature: Vec::new(),
        };

        let metadata = CoinbaseMetadata {
            height,
            reward,
            fees,
            payout,
        };

        (transaction, metadata)
    }
}

/// Convert a block hash into a pseudo transaction identifier for coinbase.
pub fn transaction_id_from_block_hash(hash: Hash256) -> TransactionId {
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(hash.as_bytes());
    TransactionId::from(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn coinbase_builder_includes_extra_nonce_in_script() {
        let recipient = Hash256::from([0x01; 32]);
        let builder = CoinbaseBuilder::new(recipient, vec![0xab]);
        let (coinbase1, metadata1) = builder.build_coinbase_with_extra_nonce(42, 50, 25, 1);
        let (coinbase2, metadata2) = builder.build_coinbase_with_extra_nonce(42, 50, 25, 2);

        assert_ne!(coinbase1.inputs[0].script, coinbase2.inputs[0].script);
        assert_eq!(metadata1.payout, 75);
        assert_eq!(metadata2.payout, 75);
    }
}
