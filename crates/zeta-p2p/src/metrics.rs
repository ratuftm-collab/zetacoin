use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Abstraction for tracking P2P network metrics.
pub trait NetworkMetrics: Send + Sync {
    fn record_peer_connected(&self);
    fn record_peer_disconnected(&self);
    fn record_bytes_sent(&self, bytes: usize);
    fn record_bytes_received(&self, bytes: usize);
    fn record_ping_latency(&self, latency_ms: u64);
    fn record_blocks_relayed(&self, count: usize);
    fn record_transactions_relayed(&self, count: usize);
    fn record_rejected_message(&self);
}

/// No-op metrics implementation for environments where metrics are optional.
#[derive(Clone, Default)]
pub struct NoOpNetworkMetrics;

impl NetworkMetrics for NoOpNetworkMetrics {
    fn record_peer_connected(&self) {}
    fn record_peer_disconnected(&self) {}
    fn record_bytes_sent(&self, _bytes: usize) {}
    fn record_bytes_received(&self, _bytes: usize) {}
    fn record_ping_latency(&self, _latency_ms: u64) {}
    fn record_blocks_relayed(&self, _count: usize) {}
    fn record_transactions_relayed(&self, _count: usize) {}
    fn record_rejected_message(&self) {}
}

/// In-memory metrics collector for testing and lightweight monitoring.
#[derive(Clone, Default)]
pub struct InMemoryNetworkMetrics {
    peer_connected: Arc<AtomicUsize>,
    peer_disconnected: Arc<AtomicUsize>,
    bytes_sent: Arc<AtomicU64>,
    bytes_received: Arc<AtomicU64>,
    ping_latency: Arc<AtomicU64>,
    latency_samples: Arc<AtomicUsize>,
    blocks_relayed: Arc<AtomicUsize>,
    transactions_relayed: Arc<AtomicUsize>,
    rejected_messages: Arc<AtomicUsize>,
}

impl InMemoryNetworkMetrics {
    /// Create a new in-memory metrics collector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of connected peer events recorded.
    pub fn peer_connected(&self) -> usize {
        self.peer_connected.load(Ordering::Relaxed)
    }

    /// Return the number of disconnected peer events recorded.
    pub fn peer_disconnected(&self) -> usize {
        self.peer_disconnected.load(Ordering::Relaxed)
    }

    /// Return the total bytes sent.
    pub fn bytes_sent(&self) -> u64 {
        self.bytes_sent.load(Ordering::Relaxed)
    }

    /// Return the total bytes received.
    pub fn bytes_received(&self) -> u64 {
        self.bytes_received.load(Ordering::Relaxed)
    }

    /// Return the number of blocks relayed.
    pub fn blocks_relayed(&self) -> usize {
        self.blocks_relayed.load(Ordering::Relaxed)
    }

    /// Return the number of transactions relayed.
    pub fn transactions_relayed(&self) -> usize {
        self.transactions_relayed.load(Ordering::Relaxed)
    }

    /// Return the number of rejected messages.
    pub fn rejected_messages(&self) -> usize {
        self.rejected_messages.load(Ordering::Relaxed)
    }

    /// Return the average recorded ping latency.
    pub fn average_ping_latency(&self) -> Option<f64> {
        let sample_count = self.latency_samples.load(Ordering::Relaxed);
        if sample_count == 0 {
            None
        } else {
            Some(self.ping_latency.load(Ordering::Relaxed) as f64 / sample_count as f64)
        }
    }
}

impl NetworkMetrics for InMemoryNetworkMetrics {
    fn record_peer_connected(&self) {
        self.peer_connected.fetch_add(1, Ordering::Relaxed);
    }

    fn record_peer_disconnected(&self) {
        self.peer_disconnected.fetch_add(1, Ordering::Relaxed);
    }

    fn record_bytes_sent(&self, bytes: usize) {
        self.bytes_sent.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    fn record_bytes_received(&self, bytes: usize) {
        self.bytes_received
            .fetch_add(bytes as u64, Ordering::Relaxed);
    }

    fn record_ping_latency(&self, latency_ms: u64) {
        self.ping_latency.fetch_add(latency_ms, Ordering::Relaxed);
        self.latency_samples.fetch_add(1, Ordering::Relaxed);
    }

    fn record_blocks_relayed(&self, count: usize) {
        self.blocks_relayed.fetch_add(count, Ordering::Relaxed);
    }

    fn record_transactions_relayed(&self, count: usize) {
        self.transactions_relayed
            .fetch_add(count, Ordering::Relaxed);
    }

    fn record_rejected_message(&self) {
        self.rejected_messages.fetch_add(1, Ordering::Relaxed);
    }
}
