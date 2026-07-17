use std::net::SocketAddr;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use async_trait::async_trait;
use hyper::{body::to_bytes, Body, Client, Request, StatusCode};
use serde_json::json;
use zeta_block::{Block as ZetaBlock, Transaction};
use zeta_p2p::{
    error::P2PResult,
    peer::{PeerInfo, PeerManager},
    types::PeerDirection,
};

use zeta_rpc::types::{MempoolInfo, MiningInfo, NetworkInfo, NodeInfo, RpcBlock};
use zeta_rpc::{
    config::RpcConfig,
    context::{
        ChainProvider, MempoolProvider, MinerProvider, NetworkProvider, NodeProvider,
        RpcContextBuilder, TransactionProvider,
    },
    middleware::AuthMiddleware,
    RpcServer,
};

struct MockNodeProvider {
    uptime_seconds: u64,
    stop_called: Arc<AtomicBool>,
}

#[async_trait]
impl NodeProvider for MockNodeProvider {
    async fn get_info(&self) -> zeta_rpc::error::Result<NodeInfo> {
        Ok(NodeInfo {
            version: "0.1.0".to_string(),
            protocol_version: 70015,
            blocks: 1,
        })
    }

    async fn uptime(&self) -> zeta_rpc::error::Result<u64> {
        Ok(self.uptime_seconds)
    }

    async fn stop(&self) -> zeta_rpc::error::Result<()> {
        self.stop_called.store(true, Ordering::SeqCst);
        Ok(())
    }
}

struct MockChainProvider;

#[async_trait]
impl ChainProvider for MockChainProvider {
    async fn get_block_count(&self) -> zeta_rpc::error::Result<u64> {
        Ok(1)
    }

    async fn get_best_block_hash(&self) -> zeta_rpc::error::Result<String> {
        Ok("0000000000000000000000000000000000000000000000000000000000000001".to_string())
    }

    async fn get_block_hash(&self, _height: u64) -> zeta_rpc::error::Result<String> {
        Ok("0000000000000000000000000000000000000000000000000000000000000001".to_string())
    }

    async fn get_block(&self, _hash: &str) -> zeta_rpc::error::Result<RpcBlock> {
        Ok(RpcBlock {
            hash: "0000000000000000000000000000000000000000000000000000000000000001".to_string(),
            confirmations: 1,
            height: 1,
            version: 1,
            previousblockhash: "0000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
            merkleroot: "0000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
            time: 0,
            difficulty: 1,
            nonce: 0,
            tx: vec![],
        })
    }

    async fn get_block_header(
        &self,
        _hash: &str,
    ) -> zeta_rpc::error::Result<zeta_rpc::types::RpcBlockHeader> {
        Ok(zeta_rpc::types::RpcBlockHeader {
            hash: "0000000000000000000000000000000000000000000000000000000000000001".to_string(),
            confirmations: 1,
            height: 1,
            version: 1,
            previousblockhash: "0000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
            merkleroot: "0000000000000000000000000000000000000000000000000000000000000000"
                .to_string(),
            time: 0,
            difficulty: 1,
            nonce: 0,
        })
    }

    async fn get_chain_tips(&self) -> zeta_rpc::error::Result<Vec<String>> {
        Ok(vec![
            "0000000000000000000000000000000000000000000000000000000000000001".to_string(),
        ])
    }

    async fn get_difficulty(&self) -> zeta_rpc::error::Result<u64> {
        Ok(1)
    }
}

struct MockTransactionProvider;

#[async_trait]
impl TransactionProvider for MockTransactionProvider {
    async fn submit_transaction(
        &self,
        _transaction: Transaction,
    ) -> zeta_rpc::error::Result<String> {
        Ok("mocktxid".to_string())
    }
}

struct MockMempoolProvider;

#[async_trait]
impl MempoolProvider for MockMempoolProvider {
    async fn get_raw_mempool(&self) -> zeta_rpc::error::Result<Vec<String>> {
        Ok(vec!["mocktxid".to_string()])
    }

    async fn get_mempool_info(&self) -> zeta_rpc::error::Result<MempoolInfo> {
        Ok(MempoolInfo {
            size: 1,
            memory_usage: 123,
        })
    }
}

struct MockMinerProvider;

#[async_trait]
impl MinerProvider for MockMinerProvider {
    async fn get_mining_info(&self) -> zeta_rpc::error::Result<MiningInfo> {
        Ok(MiningInfo {
            hash_rate: 0,
            active: false,
        })
    }

    async fn submit_block(&self, _block: ZetaBlock) -> zeta_rpc::error::Result<()> {
        Ok(())
    }
}

struct MockPeerManager;

impl PeerManager for MockPeerManager {
    fn register_peer(
        &self,
        _: SocketAddr,
        _: PeerDirection,
        _: bool,
        _: bool,
    ) -> P2PResult<String> {
        Ok("peer".to_string())
    }

    fn deregister_peer(&self, _: &String) -> P2PResult<()> {
        Ok(())
    }

    fn ban_peer(&self, _: &String, _: String) -> P2PResult<()> {
        Ok(())
    }

    fn unban_peer(&self, _: &String) -> P2PResult<()> {
        Ok(())
    }

    fn peers(&self) -> Vec<PeerInfo> {
        vec![]
    }

    fn peer_count(&self) -> usize {
        0
    }

    fn find_peer(&self, _: &String) -> Option<PeerInfo> {
        None
    }

    fn record_score(&self, _: &String, _: i32) -> P2PResult<()> {
        Ok(())
    }

    fn is_banned(&self, _: &String) -> bool {
        false
    }
}

#[async_trait]
impl NetworkProvider for MockPeerManager {
    async fn get_network_info(&self) -> zeta_rpc::error::Result<NetworkInfo> {
        Ok(NetworkInfo {
            protocol: "zeta".to_string(),
            connections: 0,
        })
    }

    async fn get_peer_info(&self) -> zeta_rpc::error::Result<Vec<PeerInfo>> {
        Ok(vec![])
    }
}

fn build_test_context() -> Arc<zeta_rpc::context::RpcContext> {
    let node_provider = Arc::new(MockNodeProvider {
        uptime_seconds: 42,
        stop_called: Arc::new(AtomicBool::new(false)),
    });
    let chain_provider = Arc::new(MockChainProvider);
    let transaction_provider = Arc::new(MockTransactionProvider);
    let mempool_provider = Arc::new(MockMempoolProvider);
    let miner_provider = Arc::new(MockMinerProvider);
    let network_provider = Arc::new(MockPeerManager);

    Arc::new(
        RpcContextBuilder::new()
            .node_provider(node_provider)
            .chain_provider(chain_provider)
            .transaction_provider(transaction_provider)
            .mempool_provider(mempool_provider)
            .miner_provider(miner_provider)
            .network_provider(network_provider)
            .build()
            .expect("Failed to build test RPC context"),
    )
}

#[tokio::test]
async fn test_rpc_getblockcount_through_server() {
    let context = build_test_context();
    let config = RpcConfig::builder().host("127.0.0.1").port(0).build();
    let server = RpcServer::builder()
        .config(config)
        .context(context.clone())
        .middleware(Arc::new(AuthMiddleware::new(None)))
        .build()
        .expect("server builder failed");
    let handle = server.start().await.expect("server failed to start");
    let uri = format!("http://{}", handle.address);
    let client = Client::new();
    let request_body =
        json!({"jsonrpc":"2.0","method":"getblockcount","params":[],"id":1}).to_string();
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(request_body))
        .expect("failed to build request");

    let response = client.request(request).await.expect("request failed");
    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = to_bytes(response.into_body())
        .await
        .expect("failed to read body");
    let json_response: serde_json::Value =
        serde_json::from_slice(&body_bytes).expect("failed to parse JSON");
    assert_eq!(json_response["result"], 1);
    handle.shutdown().await.expect("failed to shutdown");
}

#[tokio::test]
async fn test_rpc_sendrawtransaction_and_submitblock() {
    let context = build_test_context();
    let config = RpcConfig::builder().host("127.0.0.1").port(0).build();
    let server = RpcServer::builder()
        .config(config)
        .context(context)
        .middleware(Arc::new(AuthMiddleware::new(None)))
        .build()
        .expect("builder failed");
    let handle = server.start().await.expect("server start failed");
    let uri = format!("http://{}", handle.address);
    let client = Client::new();

    let raw_transaction = json!({
        "version": 1,
        "inputs": [],
        "outputs": [
            {
                "value": 100,
                "recipient": "0000000000000000000000000000000000000000000000000000000000000000",
                "script": ""
            }
        ],
        "lock_time": 0,
        "nonce": 0,
        "signature": ""
    });

    let tx_request = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-type", "application/json")
        .body(Body::from(json!({"jsonrpc":"2.0","method":"sendrawtransaction","params":[raw_transaction],"id":1}).to_string()))
        .expect("failed to build tx request");

    let tx_response = client
        .request(tx_request)
        .await
        .expect("transaction request failed");
    assert_eq!(tx_response.status(), StatusCode::OK);
    let tx_body = to_bytes(tx_response.into_body())
        .await
        .expect("failed to read tx body");
    let tx_json: serde_json::Value =
        serde_json::from_slice(&tx_body).expect("failed to parse tx response");
    assert_eq!(tx_json["result"], "mocktxid");

    let raw_block = json!({
        "header": {
            "version": 1,
            "prev_hash": "0000000000000000000000000000000000000000000000000000000000000000",
            "merkle_root": "0000000000000000000000000000000000000000000000000000000000000000",
            "timestamp": 1,
            "difficulty": 1,
            "nonce": 0,
            "height": 0,
            "chain_id": "devnet",
            "extra_data": []
        },
        "transactions": []
    });

    let block_request = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"jsonrpc":"2.0","method":"submitblock","params":[raw_block],"id":2}).to_string(),
        ))
        .expect("failed to build block request");

    let block_response = client
        .request(block_request)
        .await
        .expect("block request failed");
    assert_eq!(block_response.status(), StatusCode::OK);
    let block_body = to_bytes(block_response.into_body())
        .await
        .expect("failed to read block body");
    let block_json: serde_json::Value =
        serde_json::from_slice(&block_body).expect("failed to parse block response");
    assert_eq!(block_json["result"], true);

    handle.shutdown().await.expect("failed to shutdown");
}

#[tokio::test]
async fn test_rpc_batch_request_with_notification() {
    let context = build_test_context();
    let config = RpcConfig::builder().host("127.0.0.1").port(0).build();
    let server = RpcServer::builder()
        .config(config)
        .context(context)
        .middleware(Arc::new(AuthMiddleware::new(None)))
        .build()
        .expect("builder failed");
    let handle = server.start().await.expect("server start failed");
    let uri = format!("http://{}", handle.address);
    let client = Client::new();

    let batch = json!([
        {"jsonrpc":"2.0","method":"getblockcount","params":[],"id":1},
        {"jsonrpc":"2.0","method":"getinfo","params":[]}
    ]);

    let request = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-type", "application/json")
        .body(Body::from(batch.to_string()))
        .expect("failed to build request");

    let response = client.request(request).await.expect("request failed");
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body())
        .await
        .expect("failed to read body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("failed to parse body");
    assert!(json.is_array());
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["result"], 1);

    handle.shutdown().await.expect("failed to shutdown");
}

#[tokio::test]
async fn test_rpc_notification_returns_no_content() {
    let context = build_test_context();
    let config = RpcConfig::builder().host("127.0.0.1").port(0).build();
    let server = RpcServer::builder()
        .config(config)
        .context(context)
        .middleware(Arc::new(AuthMiddleware::new(None)))
        .build()
        .expect("builder failed");
    let handle = server.start().await.expect("server start failed");
    let uri = format!("http://{}", handle.address);
    let client = Client::new();

    let request = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"jsonrpc":"2.0","method":"getblockcount","params":[]}).to_string(),
        ))
        .expect("failed to build request");

    let response = client.request(request).await.expect("request failed");
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    handle.shutdown().await.expect("failed to shutdown");
}

#[tokio::test]
async fn test_authentication_middleware_rejects_invalid_token() {
    let context = build_test_context();
    let config = RpcConfig::builder()
        .host("127.0.0.1")
        .port(0)
        .auth_token("secret")
        .build();
    let server = RpcServer::builder()
        .config(config)
        .context(context)
        .middleware(Arc::new(AuthMiddleware::new(Some("secret".to_string()))))
        .build()
        .expect("builder failed");
    let handle = server.start().await.expect("server start failed");
    let uri = format!("http://{}", handle.address);
    let client = Client::new();

    let request = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"jsonrpc":"2.0","method":"getblockcount","params":[],"id":1}).to_string(),
        ))
        .expect("failed to build request");

    let response = client.request(request).await.expect("request failed");
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body())
        .await
        .expect("failed to read body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("failed to parse body");
    assert_eq!(json["error"]["code"], -32001);

    handle.shutdown().await.expect("failed to shutdown");
}
