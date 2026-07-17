use serde::Deserialize;
use serde_json::{json, Value};

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;

#[derive(Deserialize)]
struct NoParams;

/// Return raw transaction ids in the mempool.
pub async fn get_raw_mempool(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let _: NoParams = parse_params(&params)?;
    let txids = context.mempool_provider.get_raw_mempool().await?;
    Ok(json!(txids))
}

/// Return mempool statistics.
pub async fn get_mempool_info(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let _: NoParams = parse_params(&params)?;
    let info = context.mempool_provider.get_mempool_info().await?;
    Ok(json!({
        "size": info.size,
        "memory_usage": info.memory_usage,
    }))
}
