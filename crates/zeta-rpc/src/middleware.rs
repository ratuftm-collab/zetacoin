use hyper::Request;

use crate::auth::{extract_bearer_token, validate_bearer_token};
use crate::error::Result;

/// Middleware abstraction for RPC request handling.
pub trait RpcMiddleware: Send + Sync {
    /// Authorize an incoming request.
    fn authorize(&self, request: &Request<hyper::Body>) -> Result<()>;
}

/// HTTP bearer authorization middleware.
#[derive(Clone, Debug)]
pub struct AuthMiddleware {
    token: Option<String>,
}

impl AuthMiddleware {
    /// Create a new auth middleware instance.
    pub fn new(token: Option<String>) -> Self {
        Self { token }
    }
}

impl RpcMiddleware for AuthMiddleware {
    fn authorize(&self, request: &Request<hyper::Body>) -> Result<()> {
        let token = extract_bearer_token(request.headers());
        validate_bearer_token(token, &self.token)
    }
}

/// A no-op middleware implementation that always allows requests.
#[derive(Clone, Debug, Default)]
pub struct NoOpMiddleware;

impl RpcMiddleware for NoOpMiddleware {
    fn authorize(&self, _: &Request<hyper::Body>) -> Result<()> {
        Ok(())
    }
}
