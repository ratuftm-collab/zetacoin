use hyper::{header, Body, Response, StatusCode};
use serde::Serialize;
use serde_json::to_string;

use crate::error::{Result, RpcError};

/// Convert a serializable value into an HTTP response.
pub fn to_http_response<T: Serialize>(response: &T) -> Result<Response<Body>> {
    let body = to_string(response).map_err(|error| RpcError::InternalError(error.to_string()))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .map_err(|error| RpcError::HttpError(error.to_string()))
}

/// Create a plain text HTTP error response.
pub fn error_response(status: StatusCode, message: &str) -> Response<Body> {
    match Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Body::from(message.to_string()))
    {
        Ok(response) => response,
        Err(_) => Response::new(Body::from(message.to_string())),
    }
}
