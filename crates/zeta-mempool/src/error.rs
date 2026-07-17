use std::error::Error;
use std::fmt;

use crate::validation::ValidationError;
use zeta_common::types::TransactionId;
use zeta_common::ZetaError;

/// Errors produced by the mempool.
#[derive(Debug)]
pub enum MempoolError {
    /// The transaction already exists in the mempool.
    DuplicateTransaction(TransactionId),
    /// The transaction attempts to spend the same input twice.
    DoubleSpend(TransactionId),
    /// A referenced input is missing from the blockchain and mempool.
    MissingInput(TransactionId),
    /// The transaction signature is invalid.
    InvalidSignature(TransactionId),
    /// The transaction fee is too low.
    InvalidFee(TransactionId),
    /// The provided script is invalid or non-standard.
    InvalidScript(TransactionId),
    /// The transaction is not yet valid due to lock time.
    TimelockViolation(TransactionId),
    /// The transaction is an orphan because inputs are not yet available.
    OrphanTransaction(TransactionId),
    /// The mempool has reached its memory limit.
    MemoryLimitExceeded(TransactionId),
    /// A conflicting transaction was detected.
    ConflictDetected(TransactionId),
    /// A generic validation failure.
    ValidationFailed(TransactionId, String),
    /// A backend storage failure occurred.
    StorageFailure(String),
    /// An internal error occurred.
    InternalError(String),
}

impl fmt::Display for MempoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MempoolError::DuplicateTransaction(txid) => {
                write!(f, "duplicate transaction: {}", txid)
            }
            MempoolError::DoubleSpend(txid) => write!(f, "double spend: {}", txid),
            MempoolError::MissingInput(txid) => write!(f, "missing input for tx: {}", txid),
            MempoolError::InvalidSignature(txid) => {
                write!(f, "invalid signature for tx: {}", txid)
            }
            MempoolError::InvalidFee(txid) => write!(f, "invalid fee for tx: {}", txid),
            MempoolError::InvalidScript(txid) => write!(f, "invalid script for tx: {}", txid),
            MempoolError::TimelockViolation(txid) => {
                write!(f, "timelock violation for tx: {}", txid)
            }
            MempoolError::OrphanTransaction(txid) => {
                write!(f, "orphan transaction: {}", txid)
            }
            MempoolError::MemoryLimitExceeded(txid) => {
                write!(f, "memory limit exceeded for tx: {}", txid)
            }
            MempoolError::ConflictDetected(txid) => {
                write!(f, "conflict detected for tx: {}", txid)
            }
            MempoolError::ValidationFailed(txid, reason) => {
                write!(f, "validation failed for tx {}: {}", txid, reason)
            }
            MempoolError::StorageFailure(reason) => write!(f, "storage failure: {}", reason),
            MempoolError::InternalError(reason) => write!(f, "internal error: {}", reason),
        }
    }
}

impl Error for MempoolError {}

impl From<ZetaError> for MempoolError {
    fn from(error: ZetaError) -> Self {
        MempoolError::StorageFailure(error.to_string())
    }
}

impl From<ValidationError> for MempoolError {
    fn from(error: ValidationError) -> Self {
        match error {
            ValidationError::DuplicateTransaction(txid) => MempoolError::DuplicateTransaction(txid),
            ValidationError::DoubleSpend(txid) => MempoolError::DoubleSpend(txid),
            ValidationError::MissingInput { txid, .. } => MempoolError::MissingInput(txid),
            ValidationError::InvalidSignature(txid) => MempoolError::InvalidSignature(txid),
            ValidationError::ScriptFailure(txid) => MempoolError::InvalidScript(txid),
            ValidationError::TimelockViolation(txid) => MempoolError::TimelockViolation(txid),
            ValidationError::SequenceViolation(txid) => {
                MempoolError::ValidationFailed(txid, error.to_string())
            }
            ValidationError::ImmatureCoinbase(txid) => {
                MempoolError::ValidationFailed(txid, error.to_string())
            }
            ValidationError::DustOutput(txid) => MempoolError::InvalidFee(txid),
            ValidationError::InvalidFee(txid) => MempoolError::InvalidFee(txid),
            ValidationError::OversizedTransaction(txid) => {
                MempoolError::ValidationFailed(txid, error.to_string())
            }
            ValidationError::OverweightTransaction(txid) => {
                MempoolError::ValidationFailed(txid, error.to_string())
            }
            ValidationError::NonStandardTransaction(txid) => {
                MempoolError::ValidationFailed(txid, error.to_string())
            }
            ValidationError::ConflictDetected(txid) => MempoolError::ConflictDetected(txid),
            ValidationError::PolicyViolation(txid, reason) => {
                MempoolError::ValidationFailed(txid, reason)
            }
            ValidationError::InvalidSyntax { txid, reason } => {
                MempoolError::ValidationFailed(txid, reason)
            }
            ValidationError::InternalError(reason) => MempoolError::InternalError(reason),
        }
    }
}

/// Result type returned by mempool operations.
pub type MempoolResult<T> = std::result::Result<T, MempoolError>;
