//! Network identifier and helpers.

use crate::constants::{NETWORK_MAGIC_DEVNET, NETWORK_MAGIC_MAINNET, NETWORK_MAGIC_TESTNET};
use core::fmt;

/// Supported network identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Network {
    /// Main network
    Mainnet,
    /// Test network
    Testnet,
    /// Development network
    Devnet,
}

impl Network {
    /// Return the network magic constant.
    pub fn magic(&self) -> u32 {
        match self {
            Network::Mainnet => NETWORK_MAGIC_MAINNET,
            Network::Testnet => NETWORK_MAGIC_TESTNET,
            Network::Devnet => NETWORK_MAGIC_DEVNET,
        }
    }
}

impl fmt::Display for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Network::Mainnet => write!(f, "mainnet"),
            Network::Testnet => write!(f, "testnet"),
            Network::Devnet => write!(f, "devnet"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_magic_and_display() {
        assert_eq!(Network::Mainnet.magic(), NETWORK_MAGIC_MAINNET);
        assert_eq!(format!("{}", Network::Testnet), "testnet");
    }
}
