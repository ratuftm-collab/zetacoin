//! Common error definitions used across Zeta Coin crates.

use std::fmt;

/// Root error type for all zeta-common operations.
///
/// This enum provides a prepared hierarchy to be reused by other crates in
/// the workspace. Variants are intentionally simple and carry human-readable
/// messages; future crates may add conversion helpers or richer typed errors.
#[derive(Debug)]
pub enum ZetaError {
    /// Validation failures (business rules, invariants).
    ValidationError(String),

    /// Serialization / deserialization related errors.
    SerializationError(String),

    /// Cryptography related errors (signatures, key parsing, etc.).
    CryptoError(String),

    /// Storage backend errors (I/O, DB errors, etc.).
    StorageError(String),

    /// Network related errors (message encoding, peers, transport issues).
    NetworkError(String),

    /// Wallet-domain errors (reserved for wallet crates to reuse).
    WalletError(String),

    /// Configuration or initialization errors.
    ConfigurationError(String),

    /// Internal errors not exposed to external protocols.
    InternalError(String),

    /// Generic/legacy variant indicating an invalid amount was encountered.
    InvalidAmount(String),

    /// Generic/legacy variant indicating an invalid hash or parsing issue.
    InvalidHash(String),

    /// Variant indicating an invalid signature was provided or parsed.
    InvalidSignature(String),

    /// Variant indicating an invalid public key was provided or parsed.
    InvalidPublicKey(String),

    /// Variant indicating an invalid private key was provided or parsed.
    InvalidPrivateKey(String),

    /// Variant indicating an invalid address or parsing issue.
    InvalidAddress(String),

    /// Variant indicating an invalid encoding or checksum.
    InvalidEncoding(String),

    /// Generic/legacy parse error.
    ParseError(String),

    /// Catch-all for other errors.
    Other(String),
}

impl fmt::Display for ZetaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZetaError::ValidationError(s) => write!(f, "Validation error: {}", s),
            ZetaError::SerializationError(s) => write!(f, "Serialization error: {}", s),
            ZetaError::CryptoError(s) => write!(f, "Crypto error: {}", s),
            ZetaError::StorageError(s) => write!(f, "Storage error: {}", s),
            ZetaError::NetworkError(s) => write!(f, "Network error: {}", s),
            ZetaError::WalletError(s) => write!(f, "Wallet error: {}", s),
            ZetaError::ConfigurationError(s) => write!(f, "Configuration error: {}", s),
            ZetaError::InternalError(s) => write!(f, "Internal error: {}", s),
            ZetaError::InvalidAmount(s) => write!(f, "Invalid amount: {}", s),
            ZetaError::InvalidHash(s) => write!(f, "Invalid hash: {}", s),
            ZetaError::InvalidSignature(s) => write!(f, "Invalid signature: {}", s),
            ZetaError::InvalidPublicKey(s) => write!(f, "Invalid public key: {}", s),
            ZetaError::InvalidPrivateKey(s) => write!(f, "Invalid private key: {}", s),
            ZetaError::InvalidAddress(s) => write!(f, "Invalid address: {}", s),
            ZetaError::InvalidEncoding(s) => write!(f, "Invalid encoding: {}", s),
            ZetaError::ParseError(s) => write!(f, "Parse error: {}", s),
            ZetaError::Other(s) => write!(f, "Error: {}", s),
        }
    }
}

impl std::error::Error for ZetaError {}
