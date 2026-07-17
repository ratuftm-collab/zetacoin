//! zeta-crypto
//!
//! Cryptographic primitives for Zeta Coin.
//!
//! This crate implements Ed25519 signing, BLAKE3 hashing, Bech32m address
//! encoding/decoding and secure random byte generation. It exposes strongly
//! typed wrappers for keys, signatures and hashes and deliberately avoids
//! blockchain, wallet or networking logic.

#![deny(unsafe_code)]
#![deny(missing_docs)]

pub mod address;
pub mod derivation_path;
pub mod encoding;
pub mod hash;
pub mod hd_wallet;
pub mod keys;
pub mod mnemonic;
pub mod random;
pub mod seed;
pub mod signature;
pub mod traits;

pub use address::AddressCodec;
pub use derivation_path::DerivationPath;
pub use hash::Hash;
pub use hd_wallet::HDWallet;
pub use keys::{KeyPair, PrivateKey, PublicKey};
pub use mnemonic::{generate_mnemonic, mnemonic_to_seed, validate_mnemonic};
pub use seed::mnemonic_to_seed as seed_from_mnemonic;
pub use signature::Signature;

// Re-export ZetaError from zeta-common for convenience
pub use zeta_common::ZetaError;
