//! ZetaCoin chain module
//!
//! Core blockchain primitives: headers, blocks, chain state and interfaces.

pub use zeta_common::{Result, ZetaError as Error};

pub mod block;
pub mod header;

pub use block::Block;
pub use header::BlockHeader;

pub mod genesis;
pub use genesis::{GenesisBuilder, GenesisConfig};

pub mod chainstate;
pub use chainstate::{ChainState, ChainStateStorage, MemoryChainStateStorage};
