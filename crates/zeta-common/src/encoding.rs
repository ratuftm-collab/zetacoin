//! Encoding utilities for data serialization

use crate::Result;

/// Encode data to hexadecimal string
pub fn to_hex(data: &[u8]) -> String {
    hex::encode(data)
}

/// Decode hexadecimal string to bytes
pub fn from_hex(s: &str) -> Result<Vec<u8>> {
    hex::decode(s).map_err(|e| crate::Error::EncodingError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_hex() {
        assert_eq!(to_hex(&[0x42, 0x43]), "4243");
        assert_eq!(to_hex(&[]), "");
    }

    #[test]
    fn test_from_hex() {
        let result = from_hex("4243").unwrap();
        assert_eq!(result, vec![0x42, 0x43]);
    }

    #[test]
    fn test_from_hex_invalid() {
        assert!(from_hex("ZZ").is_err());
    }
}
