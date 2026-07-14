//! zeta-common
//!
//! Common primitives, types, traits, constants and errors used across Zeta Coin crates.
//! This crate contains no blockchain validation, mining, networking, or wallet logic.

#![deny(unsafe_code)]
#![deny(missing_docs)]

pub mod address;
pub mod amount;
pub mod config;
pub mod constants;
pub mod error;
pub mod hash;
pub mod height;
pub mod network;
pub mod result;
pub mod timestamp;
pub mod traits;
pub mod types;
pub mod version;

pub use address::Address;
pub use amount::Amount;
pub use config::Config;
pub use constants::*;
pub use error::ZetaError;
pub use hash::Hash256;
pub use height::BlockHeight;
pub use network::Network;
pub use result::Result;
pub use timestamp::Timestamp;
pub use traits::*;
pub use types::*;
pub use version::ProtocolVersion;

#[cfg(test)]
mod tests {
    // Smoke test to ensure the crate builds and re-exports work.
    use super::*;

    #[test]
    fn smoke() {
        let _ = Amount::new(0).unwrap();
        let _ = ProtocolVersion::new(1);
    }
}
