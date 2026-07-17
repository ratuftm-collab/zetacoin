//! ZetaCoin peer-to-peer networking module.
//!
//! This crate provides a production-quality P2P implementation for the ZetaCoin
//! network. It includes peer and connection management, handshake protocol,
//! message framing, message relay, peer discovery, synchronization, metrics,
//! and events.

pub mod config;
pub mod connection;
pub mod discovery;
pub mod error;
pub mod events;
pub mod handshake;
pub mod inventory;
pub mod message;
pub mod metrics;
pub mod peer;
pub mod relay;
pub mod scheduler;
pub mod service;
pub mod sync;
pub mod types;

pub use config::{P2PConfig, P2PConfigBuilder};
pub use connection::{ConnectionManager, ConnectionManagerBuilder, MessageHandler};
pub use discovery::{DnsSeeder, PeerDiscovery, SeedDiscovery, StaticPeerDiscovery};
pub use error::{P2PError, P2PResult};
pub use events::{MemoryNetworkEventPublisher, NetworkEvent, NetworkEventPublisher};
pub use handshake::HandshakeOutcome;
pub use inventory::InventoryManager;
pub use message::{
    CompactBlockMessage, FeeFilterMessage, GetHeadersMessage, InventoryType, InventoryVector,
    InventoryVector as WireInventoryVector, NetworkEnvelope, P2PMessage, RejectMessage,
    VersionMessage, WireBlock, WireBlockHeader, WireHash, WireTransaction, WireTransactionInput,
    WireTransactionOutput,
};
pub use metrics::{NetworkMetrics, NoOpNetworkMetrics};
pub use peer::{PeerId, PeerInfo, PeerManager, PeerManagerBuilder};
pub use relay::{ChainProvider, MempoolProvider, RelayManager};
pub use scheduler::{NetworkScheduler, NetworkSchedulerBuilder};
pub use service::{P2PService, P2PServiceBuilder};
pub use sync::SyncManager;
