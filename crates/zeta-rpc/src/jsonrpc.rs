use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Result, RpcError};

/// JSON-RPC 2.0 request structure.
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
    #[serde(default)]
    pub id: Option<Value>,
}

/// JSON-RPC 2.0 response structure.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
    pub id: Option<Value>,
}

/// JSON-RPC 2.0 error payload.
#[derive(Debug, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcRequest {
    /// Validate the request payload according to JSON-RPC 2.0.
    pub fn validate(&self) -> Result<()> {
        if self.jsonrpc != "2.0" {
            return Err(RpcError::InvalidRequest(
                "jsonrpc version must be '2.0'".into(),
            ));
        }
        if self.method.trim().is_empty() {
            return Err(RpcError::InvalidRequest("method is required".into()));
        }
        Ok(())
    }
}

/// JSON-RPC batch or single request message.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcMessage {
    Single(JsonRpcRequest),
    Batch(Vec<JsonRpcRequest>),
}

impl JsonRpcMessage {
    /// Parse raw bytes into a single request or a batch.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let message: JsonRpcMessage = serde_json::from_slice(bytes)?;
        match &message {
            JsonRpcMessage::Single(request) => request.validate()?,
            JsonRpcMessage::Batch(requests) => {
                if requests.is_empty() {
                    return Err(RpcError::InvalidRequest(
                        "batch request cannot be empty".into(),
                    ));
                }
                for request in requests {
                    request.validate()?;
                }
            }
        }
        Ok(message)
    }
}

impl JsonRpcResponse {
    /// Create a success response.
    pub fn success(result: Value, id: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0",
            result: Some(result),
            error: None,
            id,
        }
    }

    /// Create an error response.
    pub fn error(error: &RpcError, id: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0",
            result: None,
            error: Some(JsonRpcError {
                code: error.code(),
                message: error.message(),
                data: error.data(),
            }),
            id,
        }
    }
}
