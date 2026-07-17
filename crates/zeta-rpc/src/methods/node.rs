use serde_json::json;

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;

#[derive(serde::Deserialize)]
struct NoParams;

/// Return node-level information.
pub async fn get_info(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let info = context.node_provider.get_info().await?;
    let network = context.network_provider.get_network_info().await?;

    Ok(json!({
        "version": info.version,
        "protocolversion": info.protocol_version,
        "blocks": info.blocks,
        "connections": network.connections,
        "protocol": network.protocol,
    }))
}

/// Return node uptime.
pub async fn get_uptime(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let uptime = context.node_provider.uptime().await?;
    Ok(json!(uptime))
}

/// Stop the node.
pub async fn stop(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    context.node_provider.stop().await?;
    Ok(json!(true))
}
