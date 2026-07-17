use std::time::Duration;
use zeta_common::types::Hash256;

/// Miner configuration and limits.
#[derive(Clone, Debug)]
pub struct MinerConfig {
    /// Block version used when building mined blocks.
    pub block_version: u32,
    /// Maximum block size in bytes.
    pub max_block_size_bytes: usize,
    /// Maximum block weight in units.
    pub max_block_weight: usize,
    /// Maximum allowed signature operations in the block.
    pub max_sigops: usize,
    /// Target time between blocks in seconds.
    pub target_block_interval_secs: u64,
    /// Maximum number of mining worker threads.
    pub max_workers: usize,
    /// Coinbase recipient address hash.
    pub coinbase_recipient: Hash256,
    /// Coinbase output script.
    pub coinbase_script: Vec<u8>,
    /// Maximum number of transactions to include in a template.
    pub max_template_transactions: usize,
    /// How often the scheduler should refresh templates.
    pub template_refresh: Duration,
}

impl Default for MinerConfig {
    fn default() -> Self {
        Self {
            block_version: 1,
            max_block_size_bytes: 1_000_000,
            max_block_weight: 4_000_000,
            max_sigops: 20_000,
            target_block_interval_secs: 600,
            max_workers: 4,
            coinbase_recipient: Hash256::from([0u8; 32]),
            coinbase_script: Vec::new(),
            max_template_transactions: 2_000,
            template_refresh: Duration::from_secs(10),
        }
    }
}
