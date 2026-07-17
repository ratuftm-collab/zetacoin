use hyper::header::HeaderMap;

use crate::error::{Result, RpcError};

/// Extract bearer token from an HTTP header map.
pub fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(hyper::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
}

/// Validate that the provided bearer token matches the expected token.
pub fn validate_bearer_token(token: Option<&str>, expected: &Option<String>) -> Result<()> {
    match expected {
        Some(expected_token) => match token {
            Some(actual) if actual == expected_token => Ok(()),
            _ => Err(RpcError::AuthenticationFailed),
        },
        None => Ok(()),
    }
}
