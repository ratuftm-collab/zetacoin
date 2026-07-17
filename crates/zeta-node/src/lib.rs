//! ZetaCoin node library.
//!
//! This crate provides the [`Node`] and [`NodeBuilder`] types for running a
//! full ZetaCoin blockchain node. It orchestrates all subsystems:
//! storage, chain management, mempool, mining, P2P networking, and RPC.
//!
//! # Quick Start
//!
//! ```ignore
//! use zeta_node::{NodeBuilder, NodeConfig};
//!
//! let node = NodeBuilder::new()
//!     .with_config(NodeConfig::default())
//!     .build()
//!     .unwrap();
//! ```

pub mod builder;
pub mod config;
pub mod error;
pub mod health;
pub mod node;
pub mod providers;

pub use builder::NodeBuilder;
pub use config::NodeConfig;
pub use error::{NodeError, NodeResult};
pub use health::NodeHealth;
pub use node::Node;
