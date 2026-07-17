use thiserror::Error;

#[derive(Error, Debug)]
pub enum CliError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Wallet error: {0}")]
    Wallet(#[from] zeta_wallet::error::WalletError),

    #[error("Node error: {0}")]
    Node(#[from] zeta_node::NodeError),

    #[error("RPC error: {0}")]
    Rpc(String),

    #[error("Invalid arguments: {0}")]
    InvalidArgs(String),

    #[error("Unsupported command: {0}")]
    Unsupported(String),

    #[error("{0}")]
    Other(String),
}

impl From<reqwest::Error> for CliError {
    fn from(error: reqwest::Error) -> Self {
        CliError::Rpc(error.to_string())
    }
}

impl From<hex::FromHexError> for CliError {
    fn from(error: hex::FromHexError) -> Self {
        CliError::InvalidArgs(error.to_string())
    }
}

impl From<zeta_crypto::ZetaError> for CliError {
    fn from(error: zeta_crypto::ZetaError) -> Self {
        CliError::Other(error.to_string())
    }
}

pub type CliResult<T> = std::result::Result<T, CliError>;
