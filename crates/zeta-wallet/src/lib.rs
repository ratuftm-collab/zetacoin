//! zeta-wallet: reusable wallet library for Zeta Coin
//!
//! Public modules: account, address, builder, config, error, hd_wallet,
//! keystore, mnemonic, rpc, signer, sync, transaction_builder, utxo_selector, wallet

pub mod account;
pub mod address;
pub mod builder;
pub mod config;
pub mod error;
pub mod events;
pub mod hd_wallet;
pub mod keystore;
pub mod mnemonic;
pub mod rpc;
pub mod signer;
pub mod sync;
pub mod transaction_builder;
pub mod utxo_selector;
pub mod wallet;

pub use crate::wallet::Wallet;
