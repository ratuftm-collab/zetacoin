//! Seed helpers: converting BIP-39 mnemonic to seed suitable for SLIP-0010.

use bip39::Mnemonic;
use zeroize::Zeroizing;
use zeta_common::ZetaError;

/// Convert a validated mnemonic phrase to a 64-byte BIP-39 seed using the
/// provided passphrase (BIP-39 passphrase).
pub fn mnemonic_to_seed(mnemonic: &str, passphrase: &str) -> Result<Zeroizing<Vec<u8>>, ZetaError> {
    let m = Mnemonic::parse_in_normalized(bip39::Language::English, mnemonic)
        .map_err(|e| ZetaError::ValidationError(format!("invalid mnemonic: {}", e)))?;
    let seed = m.to_seed(passphrase);
    Ok(Zeroizing::new(seed.to_vec()))
}
