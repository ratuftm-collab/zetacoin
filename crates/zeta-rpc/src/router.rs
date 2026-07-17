use std::sync::Arc;

use crate::context::RpcContext;
use crate::error::RpcError;
use crate::jsonrpc::{JsonRpcRequest, JsonRpcResponse};
use crate::methods::{block, chain, mempool, miner, network, node, transaction};

/// RPC method router.
pub struct RpcRouter {
    context: Arc<RpcContext>,
}

impl RpcRouter {
    /// Create a new router with the provided context.
    pub fn new(context: Arc<RpcContext>) -> Self {
        Self { context }
    }

    /// Route a JSON-RPC request to the appropriate handler.
    pub async fn route(&self, request: JsonRpcRequest) -> JsonRpcResponse {
        let id = request.id.clone();
        let result = match request.method.as_str() {
            "getinfo" => node::get_info(&self.context, request.params).await,
            "uptime" => node::get_uptime(&self.context, request.params).await,
            "stop" => node::stop(&self.context, request.params).await,
            "getblockcount" => chain::get_block_count(&self.context, request.params).await,
            "getbestblockhash" => chain::get_best_block_hash(&self.context, request.params).await,
            "getblockhash" => chain::get_block_hash(&self.context, request.params).await,
            "getblock" => block::get_block(&self.context, request.params).await,
            "getblockheader" => block::get_block_header(&self.context, request.params).await,
            "getchaintips" => chain::get_chain_tips(&self.context, request.params).await,
            "getdifficulty" => chain::get_difficulty(&self.context, request.params).await,
            "sendrawtransaction" => {
                transaction::send_raw_transaction(&self.context, request.params).await
            }
            "decoderawtransaction" => {
                transaction::decode_raw_transaction(&self.context, request.params).await
            }
            "getrawmempool" => mempool::get_raw_mempool(&self.context, request.params).await,
            "getmempoolinfo" => mempool::get_mempool_info(&self.context, request.params).await,
            "getmininginfo" => miner::get_mining_info(&self.context, request.params).await,
            "submitblock" => miner::submit_block(&self.context, request.params).await,
            "getnetworkinfo" => network::get_network_info(&self.context, request.params).await,
            "getpeerinfo" => network::get_peer_info(&self.context, request.params).await,
            _ => Err(RpcError::MethodNotFound(request.method.clone())),
        };

        match result {
            Ok(value) => JsonRpcResponse::success(value, id),
            Err(error) => JsonRpcResponse::error(&error, id),
        }
    }
}
