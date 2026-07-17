//! Mnemonic (BIP-39) helpers and seed derivation for Zeta Wallet.
//!
//! Provides functions to generate and validate mnemonic phrases and to
//! convert them to a BIP-39 seed suitable for SLIP-0010 / Ed25519 key derivation.

use bip39::{Language, Mnemonic};
use rand::RngCore;
use zeta_common::ZetaError;

/// Generate a new mnemonic phrase with the given word count (12, 15, 18, 21, or 24).
/// Uses bip39 crate's `generate_in_with` helper under the hood.
pub fn generate_mnemonic(word_count: usize) -> Result<String, ZetaError> {
    // bip39 supports word counts by passing the integer directly
    // BIP-39 entropy sizes: 12->16, 15->20, 18->24, 21->28, 24->32 bytes
    let entropy_len = match word_count {
        12 => 16usize,
        15 => 20usize,
        18 => 24usize,
        21 => 28usize,
        24 => 32usize,
        _ => {
            return Err(ZetaError::ValidationError(
                "unsupported mnemonic word count".into(),
            ))
        }
    };
    let mut entropy = vec![0u8; entropy_len];
    // Use OsRng to get cryptographically secure entropy
    rand::rngs::OsRng.fill_bytes(&mut entropy);
    let m = Mnemonic::from_entropy_in(Language::English, &entropy)
        .map_err(|e| ZetaError::InternalError(format!("mnemonic generation failed: {}", e)))?;
    Ok(m.to_string())
}

/// Validate a mnemonic phrase.
pub fn validate_mnemonic(phrase: &str) -> bool {
    Mnemonic::parse_in_normalized(Language::English, phrase).is_ok()
}

/// Convert mnemonic + optional passphrase to a seed (BIP-39 seed). Returns 64-byte seed.
pub fn mnemonic_to_seed(phrase: &str, passphrase: &str) -> Result<Vec<u8>, ZetaError> {
    let m = Mnemonic::parse_in_normalized(Language::English, phrase)
        .map_err(|e| ZetaError::ValidationError(format!("invalid mnemonic: {}", e)))?;
    let seed = m.to_seed(passphrase);
    Ok(seed.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonic_roundtrip() {
        let phrase = generate_mnemonic(12).expect("generate");
        assert!(validate_mnemonic(&phrase));
        let seed = mnemonic_to_seed(&phrase, "").expect("seed");
        assert_eq!(seed.len(), 64);
    }
}
