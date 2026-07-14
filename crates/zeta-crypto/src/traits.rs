//! Crypto-related traits for zeta-crypto.

/// Trait for objects that can sign messages.
pub trait Signer {
    /// Sign an input message and return a signature in bytes.
    fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, crate::ZetaError>;
}

/// Trait for verifying signatures.
pub trait Verifier {
    /// Verify a signature for a message. Returns Ok(()) if valid.
    fn verify(&self, msg: &[u8], sig: &[u8]) -> Result<(), crate::ZetaError>;
}
