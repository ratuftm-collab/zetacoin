use serde::Deserialize;
use serde_json::{json, Value};

use crate::context::RpcContext;
use crate::error::Result;
use crate::request::parse_params;

#[derive(Deserialize)]
struct BlockParams {
    hash: String,
}

/// Return metadata for a block by hash.
pub async fn get_block(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let parsed: BlockParams = parse_params(&params)?;
    let block = context.chain_provider.get_block(&parsed.hash).await?;
    serde_json::to_value(&block)
        .map_err(|error| crate::error::RpcError::InternalError(error.to_string()))
}

/// Return header metadata for a block by hash.
pub async fn get_block_header(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let parsed: BlockParams = parse_params(&params)?;
    let header = context
        .chain_provider
        .get_block_header(&parsed.hash)
        .await?;
    Ok(json!({
        "hash": header.hash,
        "confirmations": header.confirmations,
        "height": header.height,
        "version": header.version,
        "previousblockhash": header.previousblockhash,
        "merkleroot": header.merkleroot,
        "time": header.time,
        "difficulty": header.difficulty,
        "nonce": header.nonce,
    }))
}
