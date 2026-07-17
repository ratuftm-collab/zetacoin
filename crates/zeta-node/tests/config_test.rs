//! Unit tests for `zeta_node` configuration module.

use zeta_node::config::{MiningConfig, NetworkConfig, NodeConfig, RpcConfig, StorageConfig};

#[test]
fn default_node_config_has_expected_values() {
    let cfg = NodeConfig::default();
    assert_eq!(cfg.log_level, "info");
    assert!(!cfg.mining.enabled);
    assert_eq!(cfg.rpc.port, 18443);
    assert_eq!(cfg.network.max_peers, 16);
}

#[test]
fn node_config_round_trips_through_json() {
    let cfg = NodeConfig::default();
    let json = serde_json::to_string_pretty(&cfg).expect("serialize");
    let loaded: NodeConfig = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(cfg.rpc.host, loaded.rpc.host);
    assert_eq!(cfg.rpc.port, loaded.rpc.port);
    assert_eq!(cfg.log_level, loaded.log_level);
    assert_eq!(cfg.network.max_peers, loaded.network.max_peers);
    assert_eq!(cfg.mining.enabled, loaded.mining.enabled);
}

#[test]
fn rpc_config_default_no_auth() {
    let rpc = RpcConfig::default();
    assert_eq!(rpc.host, "127.0.0.1");
    assert_eq!(rpc.port, 18443);
    assert!(rpc.auth_token.is_none());
    assert_eq!(rpc.max_body_size, 1_048_576);
}

#[test]
fn mining_config_default_is_disabled() {
    let mining = MiningConfig::default();
    assert!(!mining.enabled);
    assert_eq!(mining.worker_threads, 1);
    assert_eq!(mining.block_version, 1);
}

#[test]
fn network_config_default_max_peers() {
    let net = NetworkConfig::default();
    assert_eq!(net.max_peers, 16);
    assert_eq!(net.max_inbound_peers, 8);
    assert_eq!(net.max_outbound_peers, 8);
    assert!(net.bootstrap_peers.is_empty());
}

#[test]
fn storage_config_default_path() {
    use std::path::PathBuf;
    let s = StorageConfig::default();
    assert_eq!(s.db_path, PathBuf::from("chaindata"));
}
