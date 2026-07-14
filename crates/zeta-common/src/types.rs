//! Common type aliases used across the workspace.

pub use crate::address::Address;
pub use crate::amount::Amount;
pub use crate::hash::Hash256;
pub use crate::height::BlockHeight;
pub use crate::timestamp::Timestamp;
pub use crate::version::ProtocolVersion;

/// TransactionId is an alias for Hash256.
pub type TransactionId = Hash256;

/// BlockId is an alias for Hash256.
pub type BlockId = Hash256;
