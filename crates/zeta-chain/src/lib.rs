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

pub mod block_connect;
pub use block_connect::{
    BlockConnector, BlockConnectorBuilder, ConnectContext, ConnectError, ConnectResult,
    DisconnectResult,
};

pub mod block_index;
pub mod chain_view;
pub mod fork_tree;
pub mod rocksdb_storage;
pub mod storage;
pub use chain_view::{ChainView, ChainViewBuilder, ChainViewError, DefaultChainView};
pub use rocksdb_storage::RocksDbStorage;
pub use storage::{
    BlockIndexStorage, BlockStorage, ChainMetadata, Coin, HeaderStorage, MemoryBlockStorage,
    MemoryHeaderStorage, MemoryMetadataStorage, MemoryUTXOStorage, MemoryUndoStorage,
    MemoryWriteBatch, MetadataStorage, UTXOStorage, UndoRecord, UndoStorage, WriteBatch,
};

pub mod transaction_repository;
pub use transaction_repository::{
    MemoryTransactionRepository, TransactionBatch, TransactionRepository, TransactionStorage,
};

pub mod coin_view;
pub use coin_view::{CoinSnapshot, CoinView, CoinViewStats};

pub mod coin_cache;
pub use coin_cache::CoinCache;

pub mod coin_database;
pub use coin_database::CoinDatabase;

pub mod utxo_set;
pub use utxo_set::UTXOSet;

pub mod events;
pub use events::{BlockEvent, EventPublisher, MemoryEventPublisher};

pub mod index;
pub use index::{BlockIndex, MemoryBlockIndex};

pub mod orphan;
pub use orphan::{MemoryOrphanPool, OrphanPool};

pub mod fork;
pub use fork::{DefaultForkManager, ForkManager};
pub use fork_tree::{ForkTree, ForkTreeTrait};

pub mod validator;
pub use validator::{BlockValidator, DefaultBlockValidator, ValidationError};

pub mod pipeline;
pub use pipeline::{
    ImportContext, ImportResult, Pipeline, PipelineError, PipelineStage, StageResult,
};

pub mod chain_manager;
pub use chain_manager::{
    ChainManager, ChainManagerBuilder, ChainManagerError, ChainManagerMetrics, ChainManagerStats,
    ChainSelectionStrategy, MostWorkStrategy, NoOpMetrics, ReorgJournal,
};
