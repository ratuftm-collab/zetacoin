//! Shared Result alias for zeta-common.

use crate::error::ZetaError;

/// Shared Result type used across zeta crates.
pub type Result<T> = std::result::Result<T, ZetaError>;
