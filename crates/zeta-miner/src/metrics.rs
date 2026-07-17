use std::time::Duration;

/// Metrics hook for the mining engine.
pub trait MiningMetrics: Send + Sync {
    /// Record the total number of hash attempts.
    fn record_hash_attempts(&self, count: u64);

    /// Record that a worker has started.
    fn record_worker_started(&self, worker_id: usize);

    /// Record that a worker has stopped.
    fn record_worker_stopped(&self, worker_id: usize);

    /// Record that a valid block was found.
    fn record_block_found(&self);

    /// Record that a valid share was found.
    fn record_share_found(&self);

    /// Record that a share was rejected.
    fn record_share_rejected(&self);

    /// Record a template refresh.
    fn record_template_rebuild(&self);

    /// Record the updated hash rate.
    fn record_hash_rate(&self, hash_rate: u64);

    /// Record the average block production time.
    fn record_block_interval(&self, interval: Duration);
}

/// No-op mining metrics implementation.
pub struct NoOpMiningMetrics;

impl MiningMetrics for NoOpMiningMetrics {
    fn record_hash_attempts(&self, _count: u64) {}
    fn record_worker_started(&self, _worker_id: usize) {}
    fn record_worker_stopped(&self, _worker_id: usize) {}
    fn record_block_found(&self) {}
    fn record_share_found(&self) {}
    fn record_share_rejected(&self) {}
    fn record_template_rebuild(&self) {}
    fn record_hash_rate(&self, _hash_rate: u64) {}
    fn record_block_interval(&self, _interval: Duration) {}
}
