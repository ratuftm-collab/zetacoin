use zeta_common::types::TransactionId;

/// Hook for mempool metric collection.
pub trait MempoolMetrics: Send + Sync {
    /// Record a transaction admission.
    fn record_transaction_received(&self, txid: &TransactionId);
    /// Record a transaction acceptance.
    fn record_transaction_accepted(&self, txid: &TransactionId, fee_rate: u128);
    /// Record a transaction removal.
    fn record_transaction_removed(&self, txid: &TransactionId);
    /// Record an orphan transaction.
    fn record_orphan(&self, txid: &TransactionId);
    /// Record a transaction expiration.
    fn record_expired(&self, txid: &TransactionId);
    /// Record a conflict event.
    fn record_conflict(&self, txid: &TransactionId);
}

/// No-op metrics implementation.
pub struct NoOpMempoolMetrics;

impl MempoolMetrics for NoOpMempoolMetrics {
    fn record_transaction_received(&self, _txid: &TransactionId) {}
    fn record_transaction_accepted(&self, _txid: &TransactionId, _fee_rate: u128) {}
    fn record_transaction_removed(&self, _txid: &TransactionId) {}
    fn record_orphan(&self, _txid: &TransactionId) {}
    fn record_expired(&self, _txid: &TransactionId) {}
    fn record_conflict(&self, _txid: &TransactionId) {}
}
