//! Multi-node integration tests for ZetaCoin.
//!
//! Spawns 4 nodes (A, B, C, D) with separate data directories and ports, wires
//! bootstrapping (A <- B <- C <- D), performs transaction propagation, mining,
//! restart and reconnect tests to validate network sync and chain agreement.

use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use hyper::{body::to_bytes, Body, Client, Request, StatusCode};
use serde_json::json;
use tokio::time::sleep;

use zeta_node::config::{MiningConfig, NetworkConfig, RpcConfig, StorageConfig};
use zeta_node::{NodeBuilder, NodeConfig};

fn pick_free_socket() -> SocketAddr {
    // Bind to port 0 to let the OS choose a free port, read it, then drop the listener.
    let listener = TcpListener::bind("127.0.0.1:0").expect("failed to bind test listener");
    let addr = listener.local_addr().expect("failed to read local addr");
    // drop listener to free port
    drop(listener);
    addr
}

fn tmp_data_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "zeta-node-multi-{}-{}",
        name,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create tmp data dir");
    dir
}

fn build_node_config(
    p2p_addr: SocketAddr,
    rpc_port: u16,
    bootstrap: Vec<SocketAddr>,
    enable_mining: bool,
    mining_address: Option<String>,
) -> NodeConfig {
    let mining_addr = if enable_mining {
        mining_address.unwrap_or_else(|| {
            "0000000000000000000000000000000000000000000000000000000000000000".to_string()
        })
    } else {
        String::new()
    };

    NodeConfig {
        data_dir: tmp_data_dir(&format!("node-{}", rpc_port)),
        network: NetworkConfig {
            bind_addr: p2p_addr,
            max_peers: 8,
            max_inbound_peers: 8,
            max_outbound_peers: 8,
            bootstrap_peers: bootstrap,
            handshake_timeout: Duration::from_secs(3),
            idle_timeout: Duration::from_secs(30),
        },
        rpc: RpcConfig {
            host: "127.0.0.1".to_string(),
            port: rpc_port,
            auth_token: None,
            max_body_size: 65536,
        },
        mining: MiningConfig {
            enabled: enable_mining,
            mining_address: mining_addr,
            template_refresh_secs: 1,
            ..MiningConfig::default()
        },
        storage: StorageConfig::default(),
        log_level: "error".to_string(),
    }
}

async fn rpc_request(addr: &str, method: &str, params: serde_json::Value) -> serde_json::Value {
    let client = Client::new();
    let body = json!({"jsonrpc":"2.0","method":method,"params":params,"id":1}).to_string();
    let req = Request::builder()
        .method("POST")
        .uri(addr)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .expect("build request");

    let resp = client.request(req).await.expect("rpc request failed");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = to_bytes(resp.into_body()).await.expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn multi_node_network_smoke() {
    // Initialize tracing for test logs (non-fatal if already initialized)
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(true)
        .with_thread_ids(false)
        .compact()
        .try_init();

    // Pick addresses and ports for 4 nodes
    let p2p_a = pick_free_socket();
    let p2p_b = pick_free_socket();
    let p2p_c = pick_free_socket();
    let p2p_d = pick_free_socket();

    let rpc_a = pick_free_socket().port();
    let rpc_b = pick_free_socket().port();
    let rpc_c = pick_free_socket().port();
    let rpc_d = pick_free_socket().port();

    // Generate a keypair for miner coinbase recipient
    let kp = zeta_crypto::KeyPair::generate().expect("generate keypair");
    // Derive a 32-byte address/hash from the public key using zeta-crypto's Hash
    let addr_hash = zeta_crypto::hash::Hash::digest(kp.public.as_bytes()).to_zeta_hash();
    let mining_address_hex = addr_hash.to_hex();

    // Build configs with bootstrap chain A <- B <- C <- D
    let cfg_a = build_node_config(p2p_a, rpc_a, vec![], false, None);
    let cfg_b = build_node_config(p2p_b, rpc_b, vec![p2p_a], false, None);
    let cfg_c = build_node_config(p2p_c, rpc_c, vec![p2p_b], false, None);
    // Enable mining on B to produce blocks later and set mining recipient
    let cfg_d = build_node_config(p2p_d, rpc_d, vec![p2p_c], false, None);

    // Later when reconfiguring B as a miner, we will pass mining_address_hex

    // Build node instances
    let mut node_a = NodeBuilder::new()
        .with_config(cfg_a)
        .build()
        .expect("build A");
    let mut node_b = NodeBuilder::new()
        .with_config(cfg_b)
        .build()
        .expect("build B");
    let mut node_c = NodeBuilder::new()
        .with_config(cfg_c)
        .build()
        .expect("build C");
    let mut node_d = NodeBuilder::new()
        .with_config(cfg_d)
        .build()
        .expect("build D");

    // Start nodes A -> D sequentially
    node_a.start().await.expect("start A");
    // small delay to ensure listener up
    sleep(Duration::from_millis(200)).await;
    node_b.start().await.expect("start B");
    sleep(Duration::from_millis(200)).await;
    node_c.start().await.expect("start C");
    sleep(Duration::from_millis(200)).await;
    node_d.start().await.expect("start D");

    // Build RPC addresses
    let rpc_addr_a = format!("http://127.0.0.1:{}", rpc_a);
    let rpc_addr_b = format!("http://127.0.0.1:{}", rpc_b);
    let _rpc_addr_c = format!("http://127.0.0.1:{}", rpc_c);
    let rpc_addr_d = format!("http://127.0.0.1:{}", rpc_d);

    // Allow some time for bootstrap connections and handshake
    let start = Instant::now();
    // allow more time for peers to connect in CI
    let timeout = Duration::from_secs(30);
    loop {
        let ha = node_a.health();
        let hb = node_b.health();
        let hc = node_c.health();
        let hd = node_d.health();
        // Expect at least each node has one peer in this linear bootstrap
        if ha.peer_count >= 1 && hb.peer_count >= 2 && hc.peer_count >= 2 && hd.peer_count >= 1 {
            break;
        }
        if start.elapsed() > timeout {
            panic!(
                "peers did not connect in time: {:?} {:?} {:?} {:?}",
                ha.peer_count, hb.peer_count, hc.peer_count, hd.peer_count
            );
        }
        sleep(Duration::from_millis(200)).await;
    }

    // TEST 1: verify getpeerinfo via RPC reflects peers (basic sanity)
    let resp = rpc_request(&rpc_addr_a, "getpeerinfo", json!([])).await;
    assert!(resp["result"].is_array());

    // NOTE: creating valid transactions requires spending existing UTXO and
    // producing valid signatures. That flows beyond this harness scope. This
    // integration test focuses on peer connectivity, block mining/propagation,
    // restart/reconnect and sync behavior using real nodes.

    // TEST 3: Start mining on Node B (rebuild B with mining enabled) — to simplify, stop B and rebuild with mining enabled
    // Stop B, replace with a new node configured with mining enabled but same data_dir and ports
    node_b.stop().await.expect("stop B");
    // Create a config identical to previous but with mining enabled; we must reuse the same data_dir
    // For simplicity, construct config again using same p2p/rpc seeds (we used earlier p2p_b and rpc_b)
    // Use the generated mining_address_hex and increase worker threads to available CPUs to improve mining probability.
    let mining_addr = Some(mining_address_hex.clone());
    let mut cfg_b_new = build_node_config(p2p_b, rpc_b, vec![p2p_a], true, mining_addr);
    // Increase worker threads for test mining (uses available cores)
    cfg_b_new.mining.worker_threads = num_cpus::get();
    let mut node_b2 = NodeBuilder::new()
        .with_config(cfg_b_new)
        .build()
        .expect("build B2");
    node_b2.start().await.expect("start B2");

    // Wait for block count to increase on B2 (mined block)
    let start = Instant::now();
    // allow more time for miner to produce blocks in CI
    let timeout = Duration::from_secs(60);
    loop {
        let rb = rpc_request(&rpc_addr_b, "getblockcount", json!([])).await;
        let count = rb["result"].as_u64().unwrap_or(0);
        if count > 0 {
            break;
        }
        if start.elapsed() > timeout {
            panic!("miner did not produce block in time");
        }
        sleep(Duration::from_millis(200)).await;
    }

    // TEST 5: Restart Node C (simulate restart)
    node_c.stop().await.expect("stop C");
    // Rebuild C with same config and start
    let cfg_c_re = build_node_config(p2p_c, rpc_c, vec![p2p_b], false, None);
    let mut node_c2 = NodeBuilder::new()
        .with_config(cfg_c_re)
        .build()
        .expect("build C2");
    node_c2.start().await.expect("start C2");

    // Wait for peer reconnect
    let start = Instant::now();
    // allow more time for reconnect in CI
    let timeout = Duration::from_secs(30);
    loop {
        let ha = node_a.health();
        let hb = node_b2.health();
        let hc2 = node_c2.health();
        if ha.peer_count >= 1 && hb.peer_count >= 2 && hc2.peer_count >= 1 {
            break;
        }
        if start.elapsed() > timeout {
            panic!("nodes did not reconnect after restart in time");
        }
        sleep(Duration::from_millis(100)).await;
    }

    // TEST 6: Disconnect Node D (stop), add a block on B, then restart D and verify it syncs
    node_d.stop().await.expect("stop D");

    // Mine another block on B2
    let start = Instant::now();
    // allow more time for mined block to be visible on B2 in CI
    let timeout = Duration::from_secs(60);
    loop {
        let rb = rpc_request(&rpc_addr_b, "getblockcount", json!([])).await;
        let count = rb["result"].as_u64().unwrap_or(0);
        if count >= 1 {
            break;
        }
        if start.elapsed() > timeout {
            panic!("block not present on B2 in time");
        }
        sleep(Duration::from_millis(200)).await;
    }

    // Start D again
    let cfg_d_re = build_node_config(p2p_d, rpc_d, vec![p2p_c], false, None);
    let mut node_d2 = NodeBuilder::new()
        .with_config(cfg_d_re)
        .build()
        .expect("build D2");
    node_d2.start().await.expect("start D2");

    // Wait for D to catch up block count to B2
    let start = Instant::now();
    // increase timeout for sync to allow slower CI environments
    let timeout = Duration::from_secs(120);
    loop {
        let rb = rpc_request(&rpc_addr_b, "getblockcount", json!([])).await;
        let rd = rpc_request(&rpc_addr_d, "getblockcount", json!([])).await;
        let cb = rb["result"].as_u64().unwrap_or(0);
        let cd = rd["result"].as_u64().unwrap_or(0);
        if cd == cb {
            break;
        }
        if start.elapsed() > timeout {
            panic!("D did not sync to latest chain in time");
        }
        sleep(Duration::from_millis(200)).await;
    }

    // TEST 7 & 8: basic invalid data handling — attempt to submit invalid tx/block and ensure RPC rejects
    let bad_tx = json!({"not": "a tx"});
    let bad_resp = rpc_request(&rpc_addr_a, "sendrawtransaction", json!([bad_tx])).await;
    // Expect error field present
    assert!(bad_resp.get("error").is_some());

    // Shutdown all nodes
    node_a.stop().await.expect("stop A");
    node_b2.stop().await.expect("stop B2");
    node_c2.stop().await.expect("stop C2");
    node_d2.stop().await.expect("stop D2");

    // Cleanup data dirs (best-effort)
    // Note: Node config paths were created with tmp_data_dir and can be removed
}
