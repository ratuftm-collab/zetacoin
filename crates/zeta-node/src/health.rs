//! Node health monitoring for ZetaCoin.
//!
//! [`NodeHealth`] is a snapshot of the node's current operational state.
//! It can be queried at any time and is exposed via the RPC layer.

use std::time::Instant;

/// A snapshot of the node's current health metrics.
#[derive(Clone, Debug)]
pub struct NodeHealth {
    /// Current chain tip height.
    pub block_height: u64,

    /// Number of connected peers.
    pub peer_count: usize,

    /// Number of transactions in the mempool.
    pub mempool_size: usize,

    /// Whether the miner is currently active.
    pub mining_active: bool,

    /// Current hash rate estimate (hashes per second).
    pub hash_rate: u64,

    /// Node uptime in seconds since start.
    pub uptime_secs: u64,
}

impl NodeHealth {
    /// Create a health snapshot from the provided metrics.
    pub fn new(
        block_height: u64,
        peer_count: usize,
        mempool_size: usize,
        mining_active: bool,
        hash_rate: u64,
        started_at: Instant,
    ) -> Self {
        Self {
            block_height,
            peer_count,
            mempool_size,
            mining_active,
            hash_rate,
            uptime_secs: started_at.elapsed().as_secs(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn health_snapshot_fields() {
        let started = Instant::now();
        let health = NodeHealth::new(42, 3, 10, true, 1000, started);
        assert_eq!(health.block_height, 42);
        assert_eq!(health.peer_count, 3);
        assert_eq!(health.mempool_size, 10);
        assert!(health.mining_active);
        assert_eq!(health.hash_rate, 1000);
    }
}
