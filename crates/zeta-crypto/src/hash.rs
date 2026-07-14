//! BLAKE3 hash utilities for zeta-crypto.

use blake3;
use core::fmt;
use std::str::FromStr;
use zeta_common::Hash256 as ZHash256;
use zeta_common::ZetaError;

/// Strongly typed 256-bit hash used by zeta-crypto. Wraps a 32-byte array.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Hash([u8; 32]);

impl Hash {
    /// Hash arbitrary bytes using BLAKE3, producing a 32-byte digest.
    pub fn digest(data: &[u8]) -> Self {
        let out = blake3::hash(data);
        let mut b = [0u8; 32];
        b.copy_from_slice(out.as_bytes());
        Hash(b)
    }

    /// Create from raw bytes.
    pub fn from_bytes(b: [u8; 32]) -> Self {
        Hash(b)
    }

    /// Borrow bytes
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Convert to zeta-common's Hash256 for interop.
    pub fn to_zeta_hash(&self) -> ZHash256 {
        ZHash256::from(self.0)
    }

    /// Hex representation
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

impl FromStr for Hash {
    type Err = ZetaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.strip_prefix("0x").unwrap_or(s);
        if s.len() != 64 {
            return Err(ZetaError::InvalidHash("hex length must be 64".into()));
        }
        let bytes = hex::decode(s).map_err(|e| ZetaError::InvalidHash(e.to_string()))?;
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes);
        Ok(Hash(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blake3_hash_basic() {
        let h = Hash::digest(b"hello");
        assert_eq!(h.as_bytes().len(), 32);
    }

    #[test]
    fn blake3_hex_roundtrip() {
        let h = Hash::digest(b"data");
        let s = h.to_hex();
        let parsed: Hash = s.parse().unwrap();
        assert_eq!(parsed.as_bytes(), h.as_bytes());
    }
}
