use serde::{Deserialize, Serialize};

/// Name of the advertised P2P protocol.
pub const PROTOCOL_NAME: &str = "ZetaCoin";

/// Flags representing a peer's services.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ServiceFlags(pub u64);

impl ServiceFlags {
    /// No services.
    pub const NONE: ServiceFlags = ServiceFlags(0);

    /// Peer supports block relay.
    pub const BLOCK_RELAY: ServiceFlags = ServiceFlags(1 << 0);

    /// Peer supports transaction relay.
    pub const TRANSACTION_RELAY: ServiceFlags = ServiceFlags(1 << 1);

    /// Peer supports compact block relay.
    pub const COMPACT_BLOCK: ServiceFlags = ServiceFlags(1 << 2);
}

/// The direction of an established connection.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PeerDirection {
    Inbound,
    Outbound,
}
