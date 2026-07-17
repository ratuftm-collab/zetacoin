use serde_json::{json, Value};

use crate::context::RpcContext;
use crate::error::{Result, RpcError};
use crate::types::RawTransaction;

/// Parse a raw transaction from JSON params or hex-encoded JSON text.
fn parse_raw_transaction(params: Option<Value>) -> Result<RawTransaction> {
    if let Some(mut value) = params {
        // If params is an array, use the first element as the actual parameter
        if let Value::Array(mut arr) = value {
            if arr.is_empty() {
                return Err(RpcError::InvalidParams("missing raw transaction".into()));
            }
            value = arr.remove(0);
        }

        if let Some(hex_str) = value.as_str() {
            let bytes =
                hex::decode(hex_str).map_err(|error| RpcError::InvalidParams(error.to_string()))?;
            let raw: RawTransaction = serde_json::from_slice(&bytes)
                .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
            return Ok(raw);
        }

        let raw: RawTransaction = serde_json::from_value(value)
            .map_err(|error| RpcError::InvalidParams(error.to_string()))?;
        return Ok(raw);
    }

    Err(RpcError::InvalidParams("missing raw transaction".into()))
}

/// Submit a raw transaction to the mempool.
pub async fn send_raw_transaction(context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let raw = parse_raw_transaction(params)?;
    let transaction = raw.into_transaction()?;
    let txid = context
        .transaction_provider
        .submit_transaction(transaction)
        .await?;
    Ok(json!(txid))
}

/// Decode a raw transaction into a structured object.
pub async fn decode_raw_transaction(_context: &RpcContext, params: Option<Value>) -> Result<Value> {
    let raw = parse_raw_transaction(params)?;
    serde_json::to_value(&raw).map_err(|error| RpcError::InternalError(error.to_string()))
}
