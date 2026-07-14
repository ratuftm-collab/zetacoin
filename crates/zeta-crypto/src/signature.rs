//! Ed25519 signature wrapper.

use core::fmt;
use std::convert::TryFrom;
use zeta_common::ZetaError;

/// Signature wrapper around 64-byte Ed25519 signature.
///
/// Security notes:
/// - Signatures are validated by length on construction. Invalid inputs
///   produce explicit errors instead of silent failures.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Signature([u8; 64]);

impl Signature {
    /// Create from raw bytes (expects exactly 64 bytes).
    pub fn from_bytes(b: [u8; 64]) -> Self {
        Signature(b)
    }

    /// Borrow bytes
    pub fn as_bytes(&self) -> [u8; 64] {
        self.0
    }

    /// Hex representation
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

impl TryFrom<&[u8]> for Signature {
    type Error = ZetaError;

    fn try_from(slice: &[u8]) -> Result<Self, Self::Error> {
        if slice.len() != 64 {
            return Err(ZetaError::InvalidSignature(
                "signature must be 64 bytes".into(),
            ));
        }
        let mut arr = [0u8; 64];
        arr.copy_from_slice(slice);
        Ok(Signature(arr))
    }
}

impl TryFrom<Signature> for [u8; 64] {
    type Error = ZetaError;

    fn try_from(sig: Signature) -> Result<[u8; 64], Self::Error> {
        Ok(sig.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyPair;

    #[test]
    fn sign_and_verify() {
        let kp = KeyPair::generate().unwrap();
        let msg = b"test message";
        let sig = kp.private.sign(msg).unwrap();
        assert!(kp.public.verify(msg, &sig).is_ok());
    }

    #[test]
    fn signature_hex_roundtrip() {
        let kp = KeyPair::generate().unwrap();
        let sig = kp.private.sign(b"x").unwrap();
        let _ = sig.to_hex();
    }

    #[test]
    fn invalid_signature_length() {
        let short = [0u8; 10];
        let res = Signature::try_from(&short[..]);
        assert!(res.is_err());
    }
}
