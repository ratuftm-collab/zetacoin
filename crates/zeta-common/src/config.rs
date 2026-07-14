//! Shared configuration for zeta-based applications.

use crate::network::Network;
use crate::version::ProtocolVersion;

/// Protocol-level configuration parameters.
#[derive(Clone, Debug)]
pub struct ProtocolConfig {
    /// Protocol version in use.
    pub protocol_version: ProtocolVersion,
    /// Units per coin used by the protocol (keeps the choice centralized).
    pub units_per_coin: u64,
}

impl Default for ProtocolConfig {
    fn default() -> Self {
        ProtocolConfig {
            protocol_version: ProtocolVersion::new(1),
            units_per_coin: crate::constants::UNITS_PER_COIN,
        }
    }
}

/// Consensus-related configuration. Intentionally minimal now; serves as
/// a growth point for future consensus parameters.
#[derive(Clone, Debug, Default)]
pub struct ConsensusConfig {
    /// Placeholder for future fields.
    pub _reserved: bool,
}

/// Network-related configuration.
#[derive(Clone, Debug)]
pub struct NetworkConfig {
    /// Which network to use (mainnet/testnet/devnet).
    pub network: Network,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        NetworkConfig {
            network: Network::Mainnet,
        }
    }
}

/// Storage-related configuration (DB paths, caches, etc.)
#[derive(Clone, Debug, Default)]
pub struct StorageConfig {
    /// Placeholder for future fields.
    pub _reserved: bool,
}

/// Mining-specific configuration. Mining feature flags and limits go here in
/// the future. Presently a placeholder to reserve the structure.
#[derive(Clone, Debug, Default)]
pub struct MiningConfig {
    /// Placeholder for future fields.
    pub _reserved: bool,
}

/// Top-level Config that composes the smaller configs for extensibility while
/// preserving the previous `Config` surface area.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Protocol config
    pub protocol: ProtocolConfig,
    /// Consensus config
    pub consensus: ConsensusConfig,
    /// Network config
    pub network: NetworkConfig,
    /// Storage config
    pub storage: StorageConfig,
    /// Mining config
    pub mining: MiningConfig,
}

impl Config {
    /// Create a new Config with the provided subconfigs.
    pub fn new(
        protocol: ProtocolConfig,
        consensus: ConsensusConfig,
        network: NetworkConfig,
        storage: StorageConfig,
        mining: MiningConfig,
    ) -> Self {
        Config {
            protocol,
            consensus,
            network,
            storage,
            mining,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config() {
        let c = Config::default();
        assert_eq!(format!("{}", c.network.network), "mainnet");
        assert_eq!(c.protocol.protocol_version.value(), 1);
    }
}
