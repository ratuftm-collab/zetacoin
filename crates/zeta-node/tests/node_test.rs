//! Integration tests for `zeta_node` builder and node lifecycle.
//!
//! These tests build a full node from scratch using an ephemeral temp directory
//! to verify that all subsystems assemble and start/stop cleanly.

use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::timeout;

use zeta_node::config::{MiningConfig, NetworkConfig, RpcConfig, StorageConfig};
use zeta_node::{NodeBuilder, NodeConfig};

/// Create a temporary node config using a unique temp path.
fn tmp_config() -> NodeConfig {
    let dir = std::env::temp_dir().join(format!(
        "zeta-node-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos()
    ));

    NodeConfig {
        data_dir: dir,
        network: NetworkConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            max_peers: 2,
            max_inbound_peers: 1,
            max_outbound_peers: 1,
            bootstrap_peers: Vec::new(),
            handshake_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(30),
        },
        rpc: RpcConfig {
            host: "127.0.0.1".to_string(),
            port: 0, // random port
            auth_token: None,
            max_body_size: 65536,
        },
        mining: MiningConfig {
            enabled: false,
            ..MiningConfig::default()
        },
        storage: StorageConfig::default(),
        log_level: "error".to_string(),
    }
}

/// Build a node with the given config, returning the node.
fn build_node(config: NodeConfig) -> zeta_node::Node {
    std::fs::create_dir_all(&config.data_dir).unwrap();
    NodeBuilder::new().with_config(config).build().unwrap()
}

#[tokio::test]
async fn node_builder_builds_without_error() {
    let config = tmp_config();
    let _node = build_node(config);
}

#[tokio::test]
async fn node_start_and_stop() {
    let config = tmp_config();
    let mut node = build_node(config);

    node.start().await.unwrap();
    node.stop().await.unwrap();
}

#[tokio::test]
async fn node_run_stops_on_signal() {
    let config = tmp_config();
    let node = build_node(config);

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    // Spawn the node run in a task
    let run_handle = tokio::spawn(async move {
        node.run(shutdown_rx).await.unwrap();
    });

    // Give the node a moment to start
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Send shutdown signal
    let _ = shutdown_tx.send(());

    // Wait for graceful shutdown (max 5 seconds)
    timeout(Duration::from_secs(5), run_handle)
        .await
        .expect("node did not shut down within timeout")
        .expect("node task panicked");
}

#[tokio::test]
async fn node_health_returns_valid_snapshot() {
    let config = tmp_config();
    let mut node = build_node(config);
    node.start().await.unwrap();

    let health = node.health();
    // Chain starts at genesis (height 0)
    assert_eq!(health.block_height, 0);
    // No peers in a fresh local node
    assert_eq!(health.peer_count, 0);
    // Empty mempool
    assert_eq!(health.mempool_size, 0);
    // Mining disabled by default
    assert!(!health.mining_active);

    node.stop().await.unwrap();
}

#[tokio::test]
async fn node_second_start_loads_existing_state() {
    let config = tmp_config();
    let data_dir = config.data_dir.clone();

    // First run
    {
        let mut node = build_node(config.clone());
        node.start().await.unwrap();
        let health = node.health();
        assert_eq!(health.block_height, 0);
        node.stop().await.unwrap();
    }

    // Second run — should load existing chain state, not create new genesis
    {
        let mut node = build_node(config);
        node.start().await.unwrap();
        let health = node.health();
        assert_eq!(health.block_height, 0);
        node.stop().await.unwrap();
    }

    // Cleanup
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn node_mining_disabled_health_is_not_active() {
    let config = tmp_config();
    let mut node = build_node(config);
    node.start().await.unwrap();

    let health = node.health();
    assert!(!health.mining_active);
    assert_eq!(health.hash_rate, 0);

    node.stop().await.unwrap();
}
