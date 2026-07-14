//! RPC server implementation

/// JSON-RPC server
pub struct RpcServer;

impl RpcServer {
    /// Create a new RPC server
    pub fn new() -> Self {
        Self
    }
}

impl Default for RpcServer {
    fn default() -> Self {
        Self::new()
    }
}
