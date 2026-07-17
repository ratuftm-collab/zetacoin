//! Hash256 type implemented as a strong newtype around a 32-byte array.

use core::fmt;
use std::str::FromStr;

use crate::error::ZetaError;

/// 256-bit hash (32 bytes)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Hash256([u8; 32]);

impl Hash256 {
    /// Create from raw bytes (by reference)
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Hash256(bytes)
    }

    /// Borrow the underlying bytes
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Produce a hex representation (lowercase)
    pub fn to_hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in &self.0 {
            s.push(hex_char((b >> 4) & 0xF));
            s.push(hex_char(b & 0xF));
        }
        s
    }
}

fn hex_char(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'a' + (n - 10)) as char,
        _ => '?',
    }
}

impl fmt::Display for Hash256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

impl From<[u8; 32]> for Hash256 {
    fn from(b: [u8; 32]) -> Self {
        Hash256::from_bytes(b)
    }
}

impl FromStr for Hash256 {
    type Err = ZetaError;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let s = s.strip_prefix("0x").unwrap_or(s);
        if s.len() != 64 {
            return Err(ZetaError::InvalidHash("hex length must be 64".into()));
        }
        let mut out = [0u8; 32];
        let bytes = s.as_bytes();
        for (i, chunk) in bytes.chunks_exact(2).enumerate() {
            if i >= 32 {
                break;
            }
            let hi = hex_val(chunk[0])?;
            let lo = hex_val(chunk[1])?;
            out[i] = (hi << 4) | lo;
        }
        Ok(Hash256(out))
    }
}

pub(crate) fn hex_val(b: u8) -> Result<u8, ZetaError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(ZetaError::InvalidHash("invalid hex char".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_roundtrip_hex() {
        let raw = [0u8; 32];
        let h = Hash256::from(raw);
        assert_eq!(
            h.to_hex(),
            "0000000000000000000000000000000000000000000000000000000000000000"
        );
        let parsed: Hash256 = h.to_hex().parse().unwrap();
        assert_eq!(parsed.as_bytes(), &raw);
    }

    #[test]
    fn hash_parse_invalid() {
        let res = "abc".parse::<Hash256>();
        assert!(res.is_err());
    }
}
