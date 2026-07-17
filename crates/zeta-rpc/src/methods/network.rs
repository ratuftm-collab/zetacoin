use serde::Deserialize;
use serde_json::{json, Value};

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;

#[derive(Deserialize)]
struct NoParams;

/// Return network-related metrics.
pub async fn get_network_info(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let _: NoParams = parse_params(&params)?;
    let info = context.network_provider.get_network_info().await?;
    Ok(json!({
        "protocol": info.protocol,
        "connections": info.connections,
    }))
}

/// Return connected peer information.
pub async fn get_peer_info(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let _: NoParams = parse_params(&params)?;
    let peers = context.network_provider.get_peer_info().await?;
    let output: Vec<Value> = peers
        .into_iter()
        .map(|peer| {
            json!({
                "id": peer.id,
                "address": peer.address.to_string(),
                "inbound": peer.inbound,
                "outbound": peer.outbound,
                "score": peer.score,
                "trusted": peer.trusted,
                "whitelisted": peer.whitelisted,
                "banned": peer.banned,
            })
        })
        .collect();
    Ok(json!(output))
}
