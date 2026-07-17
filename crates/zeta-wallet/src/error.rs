use thiserror::Error;

#[derive(Error, Debug)]
pub enum WalletError {
    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("rpc error: {0}")]
    Rpc(String),

    #[error("address error: {0}")]
    Address(String),

    #[error("transaction error: {0}")]
    Transaction(String),

    #[error("signing error: {0}")]
    Signing(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("validation error: {0}")]
    Validation(String),
}

impl From<anyhow::Error> for WalletError {
    fn from(e: anyhow::Error) -> Self {
        WalletError::Storage(e.to_string())
    }
}
