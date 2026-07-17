use hyper::{body::to_bytes, Body, Request};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{Result, RpcError};
use crate::jsonrpc::JsonRpcMessage;

/// Parse the HTTP request body into a JSON-RPC request or batch.
pub async fn parse_request(request: Request<Body>, max_body_size: usize) -> Result<JsonRpcMessage> {
    let (_, body) = request.into_parts();
    let bytes = to_bytes(body)
        .await
        .map_err(|error| RpcError::InternalError(error.to_string()))?;

    if bytes.len() > max_body_size {
        return Err(RpcError::InvalidRequest("request body too large".into()));
    }

    let request = JsonRpcMessage::parse(&bytes)?;
    Ok(request)
}

/// Parse strongly typed JSON-RPC parameters.
pub fn parse_params<T>(params: &Option<Value>) -> Result<T>
where
    T: DeserializeOwned,
{
    let value = params.clone().unwrap_or(Value::Null);
    let normalized = match value {
        Value::Array(array) if array.is_empty() => Value::Null,
        Value::Array(mut array) if array.len() == 1 => array.remove(0),
        other => other,
    };
    serde_json::from_value(normalized).map_err(|error| RpcError::InvalidParams(error.to_string()))
}

/// Return the provided request ID or null when absent.
pub fn request_id(id: Option<Value>) -> Value {
    id.unwrap_or(Value::Null)
}
