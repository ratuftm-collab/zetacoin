//! Address type used across the system.

use core::fmt;
use std::str::FromStr;

use crate::error::ZetaError;
use crate::hash::Hash256;

/// Address represented as 20 bytes (typical for many chains). This is a
/// simple, strongly-typed wrapper and does not implement any checksum or
/// encoding scheme. Higher-level crates should provide concrete address
/// formats if needed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Address([u8; 20]);

impl Address {
    /// Create an Address from raw 20 bytes
    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        Address(bytes)
    }

    /// Create an Address from a Hash256 (take the last 20 bytes)
    pub fn from_hash(h: &Hash256) -> Self {
        let mut a = [0u8; 20];
        a.copy_from_slice(&h.as_bytes()[12..32]);
        Address(a)
    }

    /// Borrow the raw bytes
    pub fn as_bytes(&self) -> &[u8; 20] {
        &self.0
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in &self.0 {
            write!(f, "{:02x}", b)?;
        }
        Ok(())
    }
}

impl FromStr for Address {
    type Err = ZetaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.strip_prefix("0x").unwrap_or(s);
        if s.len() != 40 {
            return Err(ZetaError::InvalidAddress("hex length must be 40".into()));
        }
        let mut out = [0u8; 20];
        let bytes = s.as_bytes();
        for (i, chunk) in bytes.chunks_exact(2).enumerate() {
            if i >= 20 {
                break;
            }
            let hi = crate::hash::hex_val(chunk[0])?;
            let lo = crate::hash::hex_val(chunk[1])?;
            out[i] = (hi << 4) | lo;
        }
        Ok(Address(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::Hash256;

    #[test]
    fn address_from_hash_and_display() {
        let h = Hash256::from([1u8; 32]);
        let a = Address::from_hash(&h);
        assert_eq!(a.as_bytes(), &h.as_bytes()[12..32]);
        let s = format!("{}", a);
        assert_eq!(s.len(), 40);
    }

    #[test]
    fn address_parse_fail() {
        let r = "abcd".parse::<Address>();
        assert!(r.is_err());
    }
}
