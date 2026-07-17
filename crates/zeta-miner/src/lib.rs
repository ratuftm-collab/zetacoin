//! ZetaCoin miner module.
//!
//! This crate provides a modular mining engine for ZetaCoin, including block
//! template selection, coinbase construction, merkle tree assembly, proof-of-work
//! execution, and mining lifecycle management.

pub mod block_builder;
pub mod block_template;
pub mod coinbase;
pub mod config;
pub mod difficulty;
pub mod error;
pub mod events;
pub mod merkle;
pub mod metrics;
pub mod miner;
pub mod pow;
pub mod reward;
pub mod scheduler;
pub mod statistics;
pub mod worker;

pub use zeta_common::{Result, ZetaError as Error};

pub use miner::{BlockSubmitter, ChainProvider, Miner, MinerBuilder, TransactionProvider};
