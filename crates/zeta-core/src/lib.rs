//! zeta-core
//!
//! A small integration crate that exposes the shared foundational APIs from
//! `zeta-common` and `zeta-crypto` through a single public entry point.
//!
//! This crate contains no blockchain, consensus, wallet, storage, or networking
//! logic. It exists purely to simplify imports for higher-level applications.

#![deny(unsafe_code)]
#![deny(missing_docs)]

pub use zeta_common::*;

pub use zeta_crypto::encoding;
pub use zeta_crypto::random;
pub use zeta_crypto::traits::{Signer, Verifier};
pub use zeta_crypto::{AddressCodec, Hash, KeyPair, PrivateKey, PublicKey, Signature};
