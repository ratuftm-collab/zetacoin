//! Node configuration for ZetaCoin.
//!
//! Provides structured configuration types for all node subsystems.
//! Every field has a sensible default so minimal config is needed for devnet.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Top-level node configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeConfig {
    /// Directory where all node data is persisted.
    pub data_dir: PathBuf,

    /// Network / P2P configuration.
    pub network: NetworkConfig,

    /// JSON-RPC server configuration.
    pub rpc: RpcConfig,

    /// Mining configuration.
    pub mining: MiningConfig,

    /// Storage configuration.
    pub storage: StorageConfig,

    /// Log level string (e.g. "info", "debug", "trace").
    pub log_level: String,
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("./zeta-data"),
            network: NetworkConfig::default(),
            rpc: RpcConfig::default(),
            mining: MiningConfig::default(),
            storage: StorageConfig::default(),
            log_level: "info".to_string(),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────

/// P2P network configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetworkConfig {
    /// Socket address the P2P listener binds to.
    pub bind_addr: SocketAddr,

    /// Maximum number of connected peers.
    pub max_peers: usize,

    /// Maximum inbound peer connections.
    pub max_inbound_peers: usize,

    /// Maximum outbound peer connections.
    pub max_outbound_peers: usize,

    /// Bootstrap peers to connect to on startup.
    pub bootstrap_peers: Vec<SocketAddr>,

    /// Handshake timeout.
    #[serde(with = "duration_serde")]
    pub handshake_timeout: Duration,

    /// Idle connection timeout.
    #[serde(with = "duration_serde")]
    pub idle_timeout: Duration,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:8333"
                .parse()
                .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 8333))),
            max_peers: 16,
            max_inbound_peers: 8,
            max_outbound_peers: 8,
            bootstrap_peers: Vec::new(),
            handshake_timeout: Duration::from_secs(15),
            idle_timeout: Duration::from_secs(120),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────

/// JSON-RPC server configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcConfig {
    /// Host the RPC server binds to.
    pub host: String,

    /// Port the RPC server listens on.
    pub port: u16,

    /// Optional bearer auth token for RPC authentication.
    pub auth_token: Option<String>,

    /// Maximum request body size in bytes.
    pub max_body_size: usize,
}

impl Default for RpcConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 18443,
            auth_token: None,
            max_body_size: 1_048_576,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────

/// Mining configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MiningConfig {
    /// Whether mining is enabled.
    pub enabled: bool,

    /// Mining reward recipient address (hex-encoded 32-byte hash).
    pub mining_address: String,

    /// Number of mining worker threads.
    pub worker_threads: usize,

    /// Block version to use when building mined blocks.
    pub block_version: u32,

    /// How often (in seconds) to refresh block templates.
    pub template_refresh_secs: u64,
}

impl Default for MiningConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mining_address: hex::encode([0u8; 32]),
            worker_threads: 1,
            block_version: 1,
            template_refresh_secs: 10,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────

/// Storage configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StorageConfig {
    /// Path to the RocksDB database directory (relative to data_dir).
    pub db_path: PathBuf,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from("chaindata"),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Serde helpers for Duration

mod duration_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::time::Duration;

    pub fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        d.as_secs().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        let secs = u64::deserialize(d)?;
        Ok(Duration::from_secs(secs))
    }
}

// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_node_config_is_valid() {
        let cfg = NodeConfig::default();
        assert_eq!(cfg.log_level, "info");
        assert!(!cfg.mining.enabled);
        assert_eq!(cfg.rpc.port, 18443);
        assert_eq!(cfg.network.max_peers, 16);
    }

    #[test]
    fn node_config_serializes_and_deserializes() {
        let cfg = NodeConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let loaded: NodeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg.rpc.port, loaded.rpc.port);
        assert_eq!(cfg.log_level, loaded.log_level);
    }

    #[test]
    fn mining_config_default_is_disabled() {
        let mining = MiningConfig::default();
        assert!(!mining.enabled);
        assert_eq!(mining.worker_threads, 1);
    }

    #[test]
    fn rpc_config_default_values() {
        let rpc = RpcConfig::default();
        assert_eq!(rpc.host, "127.0.0.1");
        assert_eq!(rpc.port, 18443);
        assert!(rpc.auth_token.is_none());
    }

    #[test]
    fn storage_config_default_path() {
        let storage = StorageConfig::default();
        assert_eq!(storage.db_path, PathBuf::from("chaindata"));
    }

    #[test]
    fn network_config_default_max_peers() {
        let net = NetworkConfig::default();
        assert_eq!(net.max_peers, 16);
        assert!(net.bootstrap_peers.is_empty());
    }
}
