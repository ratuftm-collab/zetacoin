//! ZetaCoin merkle module
//!
//! Provides deterministic Merkle tree utilities for block merkle root
//! computation used by Zeta Coin. This crate intentionally keeps a small API
//! surface and reuses zeta-common types and errors.

pub use zeta_common::{Result, ZetaError as Error};

pub mod merkle;

pub use merkle::merkle_root;
