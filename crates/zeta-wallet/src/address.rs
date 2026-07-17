use crate::error::WalletError;
use serde::{Deserialize, Serialize};
use zeta_crypto::AddressCodec;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Address {
    // store bech32 string to avoid depending on zeta_common serde impl
    pub inner: String,
}

impl Address {
    pub fn from_public_key(
        pubkey: &zeta_crypto::PublicKey,
        hrp: &str,
    ) -> Result<Self, WalletError> {
        let codec = AddressCodec::new(hrp);
        let s = codec
            .encode(pubkey)
            .map_err(|e| WalletError::Address(e.to_string()))?;
        Ok(Address { inner: s })
    }

    pub fn validate(s: &str, hrp: &str) -> Result<bool, WalletError> {
        let codec = AddressCodec::new(hrp);
        codec
            .decode(s)
            .map(|_| true)
            .map_err(|e| WalletError::Address(e.to_string()))
    }

    pub fn from_string(s: &str, hrp: &str) -> Result<Self, WalletError> {
        let codec = AddressCodec::new(hrp);
        codec
            .decode(s)
            .map(|_| Address {
                inner: s.to_string(),
            })
            .map_err(|e| WalletError::Address(e.to_string()))
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_crypto::KeyPair;

    #[test]
    fn address_from_and_validate() {
        let kp = KeyPair::generate().expect("kp");
        let addr = Address::from_public_key(&kp.public, "zeta").expect("addr");
        let s = addr.to_string();
        assert!(Address::validate(&s, "zeta").unwrap());
        let parsed = Address::from_string(&s, "zeta").expect("from string");
        assert_eq!(parsed.to_string(), s);
    }
}
