//! Address encoding/decoding using Bech32m.
//!
//! Addresses are derived from the BLAKE3 hash of the public key and encoded
//! using the Bech32m variant. This module intentionally keeps encoding simple
//! (no script types) to provide a baseline address format. Higher-level
//! wallets may introduce richer address types.

use crate::hash::Hash;
use bech32::{self, FromBase32, ToBase32, Variant};
use zeta_common::Address as ZAddress;
use zeta_common::ZetaError;

/// AddressCodec encodes and decodes addresses using a human-readable prefix
/// and Bech32m variant.
pub struct AddressCodec {
    /// Human-readable prefix used for addresses (e.g., "zt").
    pub hrp: String,
}

impl AddressCodec {
    /// Create a new codec with the given human-readable prefix (hrp).
    pub fn new(hrp: &str) -> Self {
        AddressCodec {
            hrp: hrp.to_string(),
        }
    }

    /// Encode a public key into a bech32m address. The payload is the first
    /// 20 bytes of BLAKE3(pubkey).
    pub fn encode(&self, pubkey: &crate::keys::PublicKey) -> Result<String, ZetaError> {
        let hash = Hash::digest(pubkey.as_bytes());
        let payload = &hash.as_bytes()[0..20];
        let b32 = payload.to_base32();
        bech32::encode(&self.hrp, b32, Variant::Bech32m)
            .map_err(|e| ZetaError::ParseError(e.to_string()))
    }

    /// Decode a bech32m address and return the Address (20-byte) and raw
    /// payload bytes. Validation ensures HRP matches and variant is Bech32m.
    pub fn decode(&self, addr: &str) -> Result<ZAddress, ZetaError> {
        let (hrp, data, variant) =
            bech32::decode(addr).map_err(|e| ZetaError::ParseError(e.to_string()))?;
        if hrp != self.hrp {
            return Err(ZetaError::ParseError("hrp mismatch".into()));
        }
        if variant != Variant::Bech32m {
            return Err(ZetaError::ParseError("invalid bech32 variant".into()));
        }
        let bytes =
            Vec::<u8>::from_base32(&data).map_err(|e| ZetaError::ParseError(e.to_string()))?;
        if bytes.len() != 20 {
            return Err(ZetaError::ParseError("invalid payload length".into()));
        }
        let mut arr = [0u8; 20];
        arr.copy_from_slice(&bytes);
        Ok(ZAddress::from_bytes(arr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyPair;

    #[test]
    fn encode_decode_roundtrip() {
        let kp = KeyPair::generate().unwrap();
        let codec = AddressCodec::new("zt");
        let addr = codec.encode(&kp.public).unwrap();
        let decoded = codec.decode(&addr).unwrap();
        assert_eq!(decoded.as_bytes().len(), 20);
    }

    #[test]
    fn wrong_hrp_fails() {
        let kp = KeyPair::generate().unwrap();
        let codec = AddressCodec::new("zt");
        let addr = codec.encode(&kp.public).unwrap();
        let other = AddressCodec::new("xy");
        let res = other.decode(&addr);
        assert!(res.is_err());
    }

    #[test]
    fn tampered_address_fails_checksum() {
        let kp = KeyPair::generate().unwrap();
        let codec = AddressCodec::new("zt");
        let mut addr = codec.encode(&kp.public).unwrap();
        // tamper with last character (not case-sensitive in bech32)
        let last = addr.pop().unwrap();
        let tampered_char = if last == 'q' { 'p' } else { 'q' };
        addr.push(tampered_char);
        let res = codec.decode(&addr);
        assert!(res.is_err());
    }

    #[test]
    fn corrupted_payload_fails_length() {
        // create an address with wrong payload length by manipulating encoded data
        let kp = KeyPair::generate().unwrap();
        let codec = AddressCodec::new("zt");
        let addr = codec.encode(&kp.public).unwrap();
        // remove a character in the payload area (after hrp and '1')
        if let Some(pos) = addr.find('1') {
            // remove next char if exists
            let mut s = addr.clone();
            if pos + 2 < s.len() {
                s.remove(pos + 1);
                let res = codec.decode(&s);
                assert!(res.is_err());
            }
        }
    }
}
