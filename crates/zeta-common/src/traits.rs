//! Shared trait definitions used across the codebase.

use crate::result::Result;

/// Objects that can validate their internal invariants.
pub trait Validate {
    /// Validate the object's invariants. Return an Err(ZetaError) on failure.
    fn validate(&self) -> Result<()>;
}

/// Objects that can produce a stable hash representation.
pub trait Hashable {
    /// Produce a canonical hash for this object.
    fn hash(&self) -> crate::hash::Hash256;
}

/// Lightweight serialization trait. Implementations may forward to serde-ish
/// crates in higher-level crates. This crate only defines the trait.
pub trait Serializable {
    /// Serialize into bytes.
    fn to_bytes(&self) -> Result<Vec<u8>>;

    /// Deserialize from bytes.
    fn from_bytes(bytes: &[u8]) -> Result<Self>
    where
        Self: Sized;
}

/// Versioned objects expose a protocol version.
pub trait Versioned {
    /// Return the protocol version that produced this object.
    fn version(&self) -> crate::version::ProtocolVersion;
}
