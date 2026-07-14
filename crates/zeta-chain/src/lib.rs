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

pub mod storage;
pub use storage::{
    BlockIndexStorage, BlockStorage, ChainMetadata, Coin, HeaderStorage, MemoryBlockStorage,
    MemoryHeaderStorage, MemoryMetadataStorage, MemoryUTXOStorage, MemoryUndoStorage,
    MemoryWriteBatch, MetadataStorage, UTXOStorage, UndoRecord, UndoStorage, WriteBatch,
};

pub mod events;
pub use events::{BlockEvent, EventPublisher, MemoryEventPublisher};

pub mod index;
pub use index::{BlockIndex, MemoryBlockIndex};

pub mod orphan;
pub use orphan::{MemoryOrphanPool, OrphanPool};

pub mod fork;
pub use fork::{DefaultForkManager, ForkManager};

pub mod validator;
pub use validator::{BlockValidator, DefaultBlockValidator, ValidationError};

pub mod pipeline;
pub use pipeline::{
    ImportContext, ImportResult, Pipeline, PipelineError, PipelineStage, StageResult,
};

pub mod chain_manager;
pub use chain_manager::{BlockImportPipeline, ChainManager, DefaultChainManager};
