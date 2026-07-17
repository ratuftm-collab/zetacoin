use hyper::http::Error as HttpError;
use serde_json::Value;
use thiserror::Error;
use zeta_common::ZetaError;

/// RPC error wrapper used by the ZetaCoin RPC server.
#[derive(Debug, Error)]
pub enum RpcError {
    /// Failed to parse JSON-RPC request.
    #[error("parse error: {0}")]
    ParseError(String),

    /// The request format is invalid.
    #[error("invalid request: {0}")]
    InvalidRequest(String),

    /// The requested method was not found.
    #[error("method not found: {0}")]
    MethodNotFound(String),

    /// The provided parameters are invalid.
    #[error("invalid params: {0}")]
    InvalidParams(String),

    /// Authentication failed for the request.
    #[error("authentication failed")]
    AuthenticationFailed,

    /// The request is not allowed.
    #[error("unauthorized")]
    Unauthorized,

    /// Internal server error.
    #[error("internal error: {0}")]
    InternalError(String),

    /// A provider implementation error.
    #[error("provider error: {0}")]
    ProviderError(String),

    /// HTTP server error.
    #[error("http error: {0}")]
    HttpError(String),
}

/// Result alias for RPC operations.
pub type Result<T> = std::result::Result<T, RpcError>;

impl RpcError {
    /// Return the JSON-RPC error code for this error.
    pub fn code(&self) -> i32 {
        match self {
            RpcError::ParseError(_) => -32700,
            RpcError::InvalidRequest(_) => -32600,
            RpcError::MethodNotFound(_) => -32601,
            RpcError::InvalidParams(_) => -32602,
            RpcError::InternalError(_) => -32603,
            RpcError::AuthenticationFailed | RpcError::Unauthorized => -32001,
            RpcError::ProviderError(_) => -32000,
            RpcError::HttpError(_) => -32002,
        }
    }

    /// Return the error message.
    pub fn message(&self) -> String {
        self.to_string()
    }

    /// Return optional error data.
    pub fn data(&self) -> Option<Value> {
        None
    }
}

impl From<serde_json::Error> for RpcError {
    fn from(error: serde_json::Error) -> Self {
        RpcError::ParseError(error.to_string())
    }
}

impl From<HttpError> for RpcError {
    fn from(error: HttpError) -> Self {
        RpcError::HttpError(error.to_string())
    }
}

impl From<zeta_common::ZetaError> for RpcError {
    fn from(error: ZetaError) -> Self {
        RpcError::ProviderError(error.to_string())
    }
}

impl From<hyper::Error> for RpcError {
    fn from(error: hyper::Error) -> Self {
        RpcError::HttpError(error.to_string())
    }
}

impl From<std::num::ParseIntError> for RpcError {
    fn from(error: std::num::ParseIntError) -> Self {
        RpcError::InvalidParams(error.to_string())
    }
}

impl From<std::str::Utf8Error> for RpcError {
    fn from(error: std::str::Utf8Error) -> Self {
        RpcError::InvalidParams(error.to_string())
    }
}
