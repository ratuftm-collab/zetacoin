use serde::Deserialize;
use serde_json::json;

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;

#[derive(Deserialize)]
struct HeightParams {
    height: u64,
}

#[derive(serde::Deserialize)]
struct NoParams;

/// Return the number of blocks in the active chain.
pub async fn get_block_count(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let height = context.chain_provider.get_block_count().await?;
    Ok(json!(height))
}

/// Return the best block hash.
pub async fn get_best_block_hash(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let hash = context.chain_provider.get_best_block_hash().await?;
    Ok(json!(hash))
}

/// Return the block hash for a specific height.
pub async fn get_block_hash(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let parsed: HeightParams = parse_params(&params)?;
    let hash = context.chain_provider.get_block_hash(parsed.height).await?;
    Ok(json!(hash))
}

/// Return all chain tips (active and side tips).
pub async fn get_chain_tips(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let tips = context.chain_provider.get_chain_tips().await?;
    Ok(json!(tips))
}

/// Return current chain difficulty (as u64).
pub async fn get_difficulty(
    context: &RpcContext,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let _: NoParams = parse_params(&params)?;
    let diff = context.chain_provider.get_difficulty().await?;
    Ok(json!(diff))
}
