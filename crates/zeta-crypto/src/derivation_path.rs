//! Derivation path parsing for SLIP-0010 (Ed25519) compatible paths.
//!
//! This module provides a small wrapper around the slip10::BIP32Path parser
//! and helpers to build canonical Zeta Coin derivation paths. The coin type
//! used for Zeta is defined by COIN_TYPE_ZETA below. These helpers return
//! BIP-44/SLIP-0010 style paths using hardened (H) components as required.

use slip10::BIP32Path;
use std::str::FromStr;
use zeta_common::ZetaError;

/// Temporary Zeta Coin SLIP-0044 coin type for HD derivation. Keep as a
/// project-level constant until an official coin type is registered.
///
/// Note: this constant is intentionally public so other crates can reference
/// the canonical coin type.
pub const COIN_TYPE_ZETA: u32 = 4242;

/// Wrapper around slip10's BIP32Path to provide a stable API for the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivationPath {
    inner: BIP32Path,
}

impl DerivationPath {
    /// Parse a derivation path string like "m/44H/1337H/0H/0H/0H" or
    /// using the more common ``'`` notation (slip10 parser accepts H as in
    /// "m/0H/1H").
    pub fn parse(s: &str) -> Result<Self, ZetaError> {
        BIP32Path::from_str(s)
            .map(|p| DerivationPath { inner: p })
            .map_err(|e| ZetaError::ValidationError(format!("invalid derivation path: {}", e)))
    }

    /// Return inner slip10 BIP32Path reference
    pub fn as_inner(&self) -> &BIP32Path {
        &self.inner
    }

    /// Build the canonical account root path string: m/44'/COIN_TYPE_ZETA'/account'
    /// Returned string uses the `H` suffix accepted by the slip10 parser.
    pub fn default_account_path_str(account: u32) -> String {
        format!("m/44H/{}H/{}H", COIN_TYPE_ZETA, account)
    }

    /// Build the canonical change path string for an account: m/44'/COIN_TYPE_ZETA'/account'/change'
    /// Note: For Ed25519/SLIP-0010 we use hardened components for change to allow private-key derivation.
    pub fn default_change_path_str(account: u32, change: u32) -> String {
        format!("{}/{}H", Self::default_account_path_str(account), change)
    }

    /// Build the canonical address path string for an account/change/index:
    /// m/44'/COIN_TYPE_ZETA'/account'/change'/index'
    /// Note: For Ed25519/SLIP-0010 we use hardened components for change and index to permit private derivation.
    pub fn default_address_path_str(account: u32, change: u32, index: u32) -> String {
        format!(
            "{}/{}H",
            Self::default_change_path_str(account, change),
            index
        )
    }

    /// Convenience: return parsed DerivationPath for account root.
    pub fn default_account_path(account: u32) -> Result<Self, ZetaError> {
        Self::parse(&Self::default_account_path_str(account))
    }

    /// Convenience: return parsed DerivationPath for change path.
    pub fn default_change_path(account: u32, change: u32) -> Result<Self, ZetaError> {
        Self::parse(&Self::default_change_path_str(account, change))
    }

    /// Convenience: return parsed DerivationPath for specific address index.
    pub fn default_address_path(account: u32, change: u32, index: u32) -> Result<Self, ZetaError> {
        Self::parse(&Self::default_address_path_str(account, change, index))
    }
}

impl From<BIP32Path> for DerivationPath {
    fn from(p: BIP32Path) -> Self {
        DerivationPath { inner: p }
    }
}

impl FromStr for DerivationPath {
    type Err = ZetaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        DerivationPath::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_path_strings_and_parse() {
        let s = DerivationPath::default_account_path_str(0);
        assert!(s.contains("44H"));
        assert!(s.contains(&format!("{}H", COIN_TYPE_ZETA)));
        let p = DerivationPath::default_account_path(0).expect("parse account path");
        assert_eq!(p.as_inner().depth(), 3);

        let _addr = DerivationPath::default_address_path_str(0, 0, 0);
        let parsed = DerivationPath::default_address_path(0, 0, 0).expect("parse addr");
        // m/44H/COINH/0H/0H/0H -> depth 5
        assert_eq!(parsed.as_inner().depth(), 5);
    }

    #[test]
    fn test_invalid_path_returns_error() {
        let bad = DerivationPath::parse("not/a/path");
        assert!(bad.is_err());
    }
}
