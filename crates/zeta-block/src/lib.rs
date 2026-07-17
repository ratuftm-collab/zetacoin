//! ZetaCoin block module
//!
//! Provides block, transaction, and UTXO data structures.

pub mod block;
pub mod coin;
pub mod coins;
pub mod outpoint;
pub mod transaction;

pub use block::Block;
pub use coin::Coin;
pub use coins::Coins;
pub use outpoint::OutPoint;
pub use transaction::{Transaction, TransactionInput, TransactionOutput};
pub use zeta_common::{Result, ZetaError as Error};
