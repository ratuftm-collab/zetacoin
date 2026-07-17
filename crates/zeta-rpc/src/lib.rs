//! ZetaCoin RPC module.
//!
//! This crate provides a JSON-RPC 2.0 server for ZetaCoin, exposing node,
//! blockchain, transaction, mempool, mining, and network methods through HTTP.

pub mod auth;
pub mod config;
pub mod context;
pub mod error;
pub mod jsonrpc;
pub mod methods;
pub mod middleware;
pub mod request;
pub mod response;
pub mod router;
pub mod server;
pub mod types;

pub use config::RpcConfig;
pub use context::{
    ChainProvider, MempoolProvider, MinerProvider, NetworkProvider, NodeProvider, RpcContext,
    RpcContextBuilder, TransactionProvider,
};
pub use error::{Result, RpcError};
pub use server::{RpcServer, RpcServerBuilder, RpcServerHandle};
pub use types::{RawBlock, RawTransaction, RpcBlock, RpcTransaction};
