use crate::error::WalletError;

/// Wallet-level mnemonic utilities backed by zeta-crypto's BIP39 implementation.
pub struct WalletMnemonic;

impl WalletMnemonic {
    /// Generate a mnemonic phrase with the given word count (12,15,18,21,24)
    pub fn generate(word_count: usize) -> Result<String, WalletError> {
        zeta_crypto::generate_mnemonic(word_count).map_err(|e| WalletError::Crypto(e.to_string()))
    }

    /// Validate a mnemonic phrase
    pub fn validate(phrase: &str) -> bool {
        zeta_crypto::validate_mnemonic(phrase)
    }

    /// Convert mnemonic and optional passphrase to seed
    pub fn to_seed(phrase: &str, passphrase: &str) -> Result<Vec<u8>, WalletError> {
        zeta_crypto::mnemonic_to_seed(phrase, passphrase)
            .map_err(|e| WalletError::Crypto(e.to_string()))
    }
}
