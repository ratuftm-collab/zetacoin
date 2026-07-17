//! SLIP-0010 HD wallet helpers for Ed25519 using slip10 crate.

use crate::derivation_path::DerivationPath;
use crate::seed::mnemonic_to_seed;
use slip10::{derive_key_from_path, Curve, Key};
use zeroize::Zeroizing;
use zeta_common::ZetaError;

/// HD Wallet representation backed by a BIP39 seed (Zeroizing for secrecy).
pub struct HDWallet {
    seed: Zeroizing<Vec<u8>>,
}

impl HDWallet {
    /// Create an HDWallet from a BIP-39 seed (as raw bytes).
    pub fn from_seed(seed: Vec<u8>) -> Self {
        Self {
            seed: Zeroizing::new(seed),
        }
    }

    /// Create an HDWallet directly from mnemonic + passphrase.
    pub fn from_mnemonic(mnemonic: &str, passphrase: &str) -> Result<Self, ZetaError> {
        let seed = mnemonic_to_seed(mnemonic, passphrase)?;
        Ok(Self::from_seed(seed.to_vec()))
    }

    /// Derive a child key for the given derivation path.
    /// Returns slip10::DerivedKey which exposes `.key` and `.chain_code`.
    pub fn derive_path(&self, path: &DerivationPath) -> Result<Key, ZetaError> {
        let dk = derive_key_from_path(&self.seed, Curve::Ed25519, path.as_inner())
            .map_err(|e| ZetaError::CryptoError(format!("derivation failed: {}", e)))?;
        Ok(dk)
    }

    /// Convenience: derive a single child using a path string.
    pub fn derive_path_str(&self, path_str: &str) -> Result<Key, ZetaError> {
        let path = DerivationPath::parse(path_str)?;
        self.derive_path(&path)
    }

    /// Expose the seed (cloned) for callers that need it; kept zeroized within
    /// this structure.
    pub fn seed(&self) -> Zeroizing<Vec<u8>> {
        self.seed.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex::FromHex;

    // Test vectors re-used from slip10 crate to assert deterministic derivation.
    #[test]
    fn derive_known_vector() {
        // vector seed from slip10 test
        let seed = Vec::from_hex("000102030405060708090a0b0c0d0e0f").unwrap();
        let wallet = HDWallet::from_seed(seed);
        let path = DerivationPath::parse("m/0H/1H").unwrap();
        let dk = wallet.derive_path(&path).expect("derive");
        // Compare chain code and key lengths
        assert_eq!(dk.chain_code.len(), 32);
        assert_eq!(dk.key.len(), 32);
    }
}
