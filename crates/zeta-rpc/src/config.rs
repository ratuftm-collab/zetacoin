use serde::{Deserialize, Serialize};

/// RPC server configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcConfig {
    /// Host bind address.
    pub host: String,
    /// Port bind address.
    pub port: u16,
    /// Optional bearer authentication token.
    pub auth_token: Option<String>,
    /// Maximum request body size in bytes.
    pub max_body_size: usize,
}

impl RpcConfig {
    /// Create a builder for rpc configuration.
    pub fn builder() -> RpcConfigBuilder {
        RpcConfigBuilder::new()
    }

    /// Returns the http bind address.
    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Builder for [`RpcConfig`].
pub struct RpcConfigBuilder {
    host: String,
    port: u16,
    auth_token: Option<String>,
    max_body_size: usize,
}

impl Default for RpcConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl RpcConfigBuilder {
    /// Create a new rpc config builder with defaults.
    pub fn new() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 18443,
            auth_token: None,
            max_body_size: 1_048_576,
        }
    }

    /// Set the bind host.
    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = host.into();
        self
    }

    /// Set the bind port.
    pub fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    /// Set the bearer authentication token.
    pub fn auth_token(mut self, token: impl Into<String>) -> Self {
        self.auth_token = Some(token.into());
        self
    }

    /// Set the maximum request body size in bytes.
    pub fn max_body_size(mut self, max_body_size: usize) -> Self {
        self.max_body_size = max_body_size;
        self
    }

    /// Build the final rpc config.
    pub fn build(self) -> RpcConfig {
        RpcConfig {
            host: self.host,
            port: self.port,
            auth_token: self.auth_token,
            max_body_size: self.max_body_size,
        }
    }
}
