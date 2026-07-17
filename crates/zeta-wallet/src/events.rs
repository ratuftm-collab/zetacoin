use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WalletEvent {
    AccountCreated { id: String, label: String },
    AccountRemoved { id: String },
    BalanceChanged { id: String, balance: u64 },
    TransactionCreated { txid: String },
    TransactionConfirmed { txid: String, confirmations: u64 },
    SyncStarted,
    SyncFinished,
}
