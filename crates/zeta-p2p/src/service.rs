use std::net::SocketAddr;
use std::sync::{Arc, Mutex, Weak};

use crate::config::P2PConfig;
use crate::connection::{ConnectionManager, MessageHandler};
use crate::error::{P2PError, P2PResult};
use crate::events::{MemoryNetworkEventPublisher, NetworkEvent, NetworkEventPublisher};
use crate::message::P2PMessage;
use crate::metrics::{NetworkMetrics, NoOpNetworkMetrics};
use crate::peer::{PeerManager, PeerManagerBuilder, PeerRegistry};
use crate::relay::{ChainProvider, MempoolProvider, RelayManager};
use crate::scheduler::NetworkSchedulerBuilder;
use crate::sync::SyncManager;

/// Main P2P service glue layer.
pub struct P2PService {
    config: P2PConfig,
    peer_manager: Arc<dyn PeerManager>,
    connection_manager: Arc<ConnectionManager>,
    relay_manager: Arc<RelayManager>,
    sync_manager: Arc<SyncManager>,
    scheduler: Arc<crate::scheduler::NetworkScheduler>,
    event_publisher: Arc<dyn NetworkEventPublisher>,
    metrics: Arc<dyn NetworkMetrics>,
}

/// Builder for [`P2PService`].
pub struct P2PServiceBuilder {
    config: Option<P2PConfig>,
    peer_manager: Option<Arc<dyn PeerManager>>,
    event_publisher: Option<Arc<dyn NetworkEventPublisher>>,
    metrics: Option<Arc<dyn NetworkMetrics>>,
    chain_provider: Option<Arc<dyn ChainProvider>>,
    mempool_provider: Option<Arc<dyn MempoolProvider>>,
}

impl Default for P2PServiceBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl P2PServiceBuilder {
    /// Create a new P2P service builder.
    pub fn new() -> Self {
        Self {
            config: None,
            peer_manager: None,
            event_publisher: None,
            metrics: None,
            chain_provider: None,
            mempool_provider: None,
        }
    }

    /// Set the P2P configuration.
    pub fn config(mut self, config: P2PConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set a custom peer manager.
    pub fn peer_manager(mut self, peer_manager: Arc<dyn PeerManager>) -> Self {
        self.peer_manager = Some(peer_manager);
        self
    }

    /// Set a custom event publisher.
    pub fn event_publisher(mut self, publisher: Arc<dyn NetworkEventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set a custom metrics collector.
    pub fn metrics(mut self, metrics: Arc<dyn NetworkMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Set an optional chain provider for block processing.
    pub fn chain_provider(mut self, provider: Arc<dyn ChainProvider>) -> Self {
        self.chain_provider = Some(provider);
        self
    }

    /// Set an optional mempool provider for transaction processing.
    pub fn mempool_provider(mut self, provider: Arc<dyn MempoolProvider>) -> Self {
        self.mempool_provider = Some(provider);
        self
    }

    /// Build the service instance.
    pub fn build(self) -> P2PResult<Arc<P2PService>> {
        let config = self.config.unwrap_or_default();
        let peer_manager = self.peer_manager.unwrap_or_else(|| {
            Arc::new(
                PeerManagerBuilder::new()
                    .build(&config)
                    .unwrap_or_else(|_| PeerRegistry::new(&config)),
            )
        });
        let event_publisher = self
            .event_publisher
            .unwrap_or_else(|| Arc::new(MemoryNetworkEventPublisher::default()));
        let metrics = self.metrics.unwrap_or_else(|| Arc::new(NoOpNetworkMetrics));

        let message_handler = Arc::new(MessageHandlerProxy {
            inner: Mutex::new(Weak::new()),
        });

        let connection_manager = Arc::new(
            ConnectionManager::builder()
                .config(config.clone())
                .peer_manager(peer_manager.clone())
                .message_handler(message_handler.clone())
                .event_publisher(event_publisher.clone())
                .metrics(metrics.clone())
                .build()?,
        );

        let relay_manager = Arc::new(RelayManager::new(
            connection_manager.clone(),
            event_publisher.clone(),
            self.chain_provider.clone(),
            self.mempool_provider.clone(),
        ));

        let sync_manager = Arc::new(SyncManager::new(
            connection_manager.clone(),
            event_publisher.clone(),
        ));

        let scheduler = Arc::new(
            NetworkSchedulerBuilder::new()
                .config(config.clone())
                .connection_manager(connection_manager.clone())
                .event_publisher(event_publisher.clone())
                .build()?,
        );

        let service = Arc::new(P2PService {
            config: config.clone(),
            peer_manager: peer_manager.clone(),
            connection_manager,
            relay_manager,
            sync_manager,
            scheduler,
            event_publisher: event_publisher.clone(),
            metrics: metrics.clone(),
        });

        *message_handler
            .inner
            .lock()
            .map_err(|e| P2PError::InternalError(e.to_string()))? = Arc::downgrade(&service);

        Ok(service)
    }
}

impl P2PService {
    /// Create a builder for a new P2P service.
    pub fn builder() -> P2PServiceBuilder {
        P2PServiceBuilder::new()
    }

    /// Start the P2P service.
    pub async fn start(self: Arc<Self>) -> P2PResult<()> {
        self.connection_manager.clone().start().await?;
        self.scheduler.clone().start();
        Ok(())
    }

    /// Stop the P2P service.
    pub async fn stop(&self) -> P2PResult<()> {
        self.scheduler.stop();
        self.connection_manager.stop().await
    }

    /// Connect to a remote peer.
    pub async fn connect_peer(&self, address: SocketAddr) -> P2PResult<()> {
        self.connection_manager.clone().connect_peer(address).await
    }

    /// Broadcast a transaction to connected peers.
    pub fn broadcast_transaction(
        &self,
        transaction: &crate::message::WireTransaction,
    ) -> P2PResult<()> {
        self.relay_manager.relay_transaction(transaction)
    }

    /// Broadcast a block to connected peers.
    pub fn broadcast_block(&self, block: &crate::message::WireBlock) -> P2PResult<()> {
        self.relay_manager.relay_block(block)
    }

    /// Request headers from all connected peers.
    pub fn request_headers(&self, locator_hashes: Vec<crate::message::WireHash>) -> P2PResult<()> {
        self.sync_manager.request_headers(locator_hashes)
    }

    /// Return the list of connected peer IDs.
    pub fn connected_peers(&self) -> Vec<String> {
        self.connection_manager.connected_peers()
    }

    /// Return the current P2P configuration.
    pub fn config(&self) -> &P2PConfig {
        &self.config
    }

    /// Return the current peer count.
    pub fn peer_count(&self) -> usize {
        self.peer_manager.peer_count()
    }

    /// Return the configured network metrics collector.
    pub fn metrics(&self) -> Arc<dyn NetworkMetrics> {
        self.metrics.clone()
    }
}

impl MessageHandler for P2PService {
    fn handle_message(&self, peer_id: &crate::peer::PeerId, message: P2PMessage) -> P2PResult<()> {
        match message {
            P2PMessage::Tx(tx) => self.relay_manager.handle_transaction(peer_id, tx),
            P2PMessage::Block(block) => self.relay_manager.handle_block(peer_id, block),
            P2PMessage::Headers(headers) => {
                self.event_publisher
                    .publish(NetworkEvent::HeadersReceived {
                        peer_id: peer_id.to_string(),
                        count: headers.len(),
                    })?;
                self.sync_manager.notify_sync_completed(peer_id.to_string())
            }
            P2PMessage::GetHeaders(_) => Ok(()),
            P2PMessage::GetData(_) => Ok(()),
            P2PMessage::Inv(_) => Ok(()),
            P2PMessage::Addr(_) => Ok(()),
            P2PMessage::GetAddr => Ok(()),
            P2PMessage::Ping(_) => Ok(()),
            P2PMessage::Pong(_) => Ok(()),
            P2PMessage::Reject(_) => Ok(()),
            P2PMessage::NotFound(_) => Ok(()),
            P2PMessage::SendHeaders => Ok(()),
            P2PMessage::FeeFilter(_) => Ok(()),
            P2PMessage::CompactBlock(_) => Ok(()),
            P2PMessage::Version(_) | P2PMessage::VerAck => Ok(()),
        }
    }
}

struct MessageHandlerProxy {
    inner: Mutex<Weak<P2PService>>,
}

impl MessageHandler for MessageHandlerProxy {
    fn handle_message(&self, peer_id: &crate::peer::PeerId, message: P2PMessage) -> P2PResult<()> {
        let inner = self
            .inner
            .lock()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;
        if let Some(service) = inner.upgrade() {
            service.handle_message(peer_id, message)
        } else {
            Err(P2PError::InternalError(
                "P2P service has been dropped".into(),
            ))
        }
    }
}
