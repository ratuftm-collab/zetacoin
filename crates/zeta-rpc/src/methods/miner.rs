use serde::Deserialize;
use serde_json::{json, Value};

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;
use crate::types::RawBlock;

#[derive(Deserialize)]
struct NoParams;

/// Return mining metrics.
pub async fn get_mining_info(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let _: NoParams = parse_params(&params)?;
    let info = context.miner_provider.get_mining_info().await?;
    Ok(json!({
        "hash_rate": info.hash_rate,
        "active": info.active,
    }))
}

/// Submit a mined block for validation.
pub async fn submit_block(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let raw_block: RawBlock = parse_params(&params)?;
    let block = raw_block.into_block()?;
    context.miner_provider.submit_block(block).await?;
    Ok(json!(true))
}
