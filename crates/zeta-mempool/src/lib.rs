//! Transaction mempool implementation for ZetaCoin.
//!
//! This crate provides a production-grade transaction mempool designed to be
//! backend-agnostic, modular, and suitable for integration with full nodes,
//! miners, RPC services, and broader transaction admission logic.

pub mod config;
pub mod error;
pub mod events;
pub mod mempool;
pub mod metrics;
pub mod types;
pub mod validation;

pub use config::MempoolConfig;
pub use error::{MempoolError, MempoolResult};
pub use events::{MemoryMempoolEventPublisher, MempoolEvent, MempoolEventPublisher};
pub use mempool::{Mempool, MempoolBuilder};
pub use metrics::{MempoolMetrics, NoOpMempoolMetrics};
pub use types::{InputReference, OrphanEntry, TransactionEntry};
pub use validation::{
    ConsensusPolicy, EventPublisher, NetworkPolicy, NoOpValidationMetrics, TransactionValidator,
    ValidationError, ValidationMetrics, ValidationPipeline, ValidationPipelineBuilder,
    ValidationResult, ValidationStage,
};
