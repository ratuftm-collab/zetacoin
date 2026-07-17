use std::sync::atomic::{AtomicU64, Ordering};

/// Mining statistics snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MiningStatisticsSnapshot {
    /// Current hash rate in hashes per second.
    pub current_hash_rate: u64,
    /// Average hash rate in hashes per second.
    pub average_hash_rate: u64,
    /// Best hash rate observed.
    pub best_hash_rate: u64,
    /// Accepted shares count.
    pub shares_accepted: u64,
    /// Rejected shares count.
    pub shares_rejected: u64,
    /// Blocks found count.
    pub blocks_found: u64,
    /// Templates rebuilt count.
    pub template_rebuild_count: u64,
}

/// Thread-safe mining statistics collector.
#[derive(Debug, Default)]
pub struct MiningStatistics {
    current_hash_rate: AtomicU64,
    average_hash_rate: AtomicU64,
    best_hash_rate: AtomicU64,
    shares_accepted: AtomicU64,
    shares_rejected: AtomicU64,
    blocks_found: AtomicU64,
    template_rebuild_count: AtomicU64,
}

impl MiningStatistics {
    /// Create a new statistics collector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the current hash rate.
    pub fn update_hash_rate(&self, hash_rate: u64) {
        self.current_hash_rate.store(hash_rate, Ordering::Relaxed);
        self.average_hash_rate.store(
            (self.average_hash_rate.load(Ordering::Relaxed) + hash_rate) / 2,
            Ordering::Relaxed,
        );
        self.best_hash_rate.fetch_max(hash_rate, Ordering::Relaxed);
    }

    /// Record a found block.
    pub fn record_block_found(&self) {
        self.blocks_found.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an accepted share.
    pub fn record_share_accepted(&self) {
        self.shares_accepted.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a rejected share.
    pub fn record_share_rejected(&self) {
        self.shares_rejected.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a template rebuild event.
    pub fn record_template_rebuild(&self) {
        self.template_rebuild_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Snapshot the current statistics.
    pub fn snapshot(&self) -> MiningStatisticsSnapshot {
        MiningStatisticsSnapshot {
            current_hash_rate: self.current_hash_rate.load(Ordering::Relaxed),
            average_hash_rate: self.average_hash_rate.load(Ordering::Relaxed),
            best_hash_rate: self.best_hash_rate.load(Ordering::Relaxed),
            shares_accepted: self.shares_accepted.load(Ordering::Relaxed),
            shares_rejected: self.shares_rejected.load(Ordering::Relaxed),
            blocks_found: self.blocks_found.load(Ordering::Relaxed),
            template_rebuild_count: self.template_rebuild_count.load(Ordering::Relaxed),
        }
    }
}
