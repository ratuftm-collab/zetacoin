use std::sync::Arc;

use crate::connection::ConnectionManager;
use crate::error::P2PResult;
use crate::events::NetworkEventPublisher;
use crate::message::{GetHeadersMessage, InventoryVector, P2PMessage, WireHash};

/// Simple synchronization manager for header and block sync.
pub struct SyncManager {
    connection_manager: Arc<ConnectionManager>,
    event_publisher: Arc<dyn NetworkEventPublisher>,
}

impl SyncManager {
    /// Create a new sync manager.
    pub fn new(
        connection_manager: Arc<ConnectionManager>,
        event_publisher: Arc<dyn NetworkEventPublisher>,
    ) -> Self {
        Self {
            connection_manager,
            event_publisher,
        }
    }

    /// Request headers from all connected peers using a locator.
    pub fn request_headers(&self, locator_hashes: Vec<WireHash>) -> P2PResult<()> {
        let request = GetHeadersMessage {
            locator_hashes,
            stop_hash: None,
        };

        self.connection_manager
            .broadcast_message(P2PMessage::GetHeaders(request))
    }

    /// Request block data by inventory vector.
    pub fn request_data(&self, inventory: Vec<InventoryVector>) -> P2PResult<()> {
        self.connection_manager
            .broadcast_message(P2PMessage::GetData(inventory))
    }

    /// Notify listeners that sync has started with the specified peer.
    pub fn notify_sync_started(&self, peer_id: String) -> P2PResult<()> {
        self.event_publisher
            .publish(crate::events::NetworkEvent::SyncStarted { peer_id })
    }

    /// Notify listeners that sync has completed with the specified peer.
    pub fn notify_sync_completed(&self, peer_id: String) -> P2PResult<()> {
        self.event_publisher
            .publish(crate::events::NetworkEvent::SyncCompleted { peer_id })
    }
}
