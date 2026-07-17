use std::time::Duration;

/// Mempool configuration and resource limits.
#[derive(Clone, Debug)]
pub struct MempoolConfig {
    /// Maximum memory usage permitted for accepted mempool transactions.
    pub max_memory_bytes: usize,
    /// Maximum size for a single transaction.
    pub max_transaction_size_bytes: usize,
    /// Maximum number of orphan transactions to retain.
    pub max_orphan_transactions: usize,
    /// Maximum lifetime for an orphan transaction before expiration.
    pub orphan_ttl: Duration,
    /// Minimum fee rate in satoshis per thousand bytes.
    pub min_fee_rate: u128,
    /// Dust threshold for outputs in smallest units.
    pub dust_threshold: u64,
    /// Target block size for package selection.
    pub target_block_size_bytes: usize,
    /// Target block weight for package selection.
    pub target_block_weight: usize,
    /// Minimum transaction fee in smallest units.
    pub min_fee: u64,
}

impl Default for MempoolConfig {
    fn default() -> Self {
        Self {
            max_memory_bytes: 10 * 1024 * 1024,
            max_transaction_size_bytes: 100_000,
            max_orphan_transactions: 1000,
            orphan_ttl: Duration::from_secs(60 * 60),
            min_fee_rate: 1000,
            dust_threshold: 1,
            target_block_size_bytes: 1_000_000,
            target_block_weight: 4_000_000,
            min_fee: 1000,
        }
    }
}

impl MempoolConfig {
    /// Create a new configuration with default production-friendly limits.
    pub fn new() -> Self {
        Self::default()
    }
}
