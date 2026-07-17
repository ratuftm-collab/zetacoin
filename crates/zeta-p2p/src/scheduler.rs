use rand::random;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::time::interval as tokio_interval;

use crate::config::P2PConfig;
use crate::connection::ConnectionManager;
use crate::discovery::PeerDiscovery;
use crate::error::P2PResult;
use crate::events::NetworkEventPublisher;
use crate::message::{P2PMessage, PingMessage};
use crate::relay::RelayManager;

/// Scheduler for periodic P2P network tasks.
pub struct NetworkScheduler {
    config: P2PConfig,
    connection_manager: Arc<ConnectionManager>,
    event_publisher: Arc<dyn NetworkEventPublisher>,
    relay_manager: Option<Arc<RelayManager>>,
    peer_discovery: Option<Arc<dyn PeerDiscovery>>,
    stop_signal: Arc<AtomicBool>,
}

/// Builder for [`NetworkScheduler`].
pub struct NetworkSchedulerBuilder {
    config: Option<P2PConfig>,
    connection_manager: Option<Arc<ConnectionManager>>,
    event_publisher: Option<Arc<dyn NetworkEventPublisher>>,
    relay_manager: Option<Arc<RelayManager>>,
    peer_discovery: Option<Arc<dyn PeerDiscovery>>,
}

impl Default for NetworkSchedulerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkSchedulerBuilder {
    /// Create a new scheduler builder.
    pub fn new() -> Self {
        Self {
            config: None,
            connection_manager: None,
            event_publisher: None,
            relay_manager: None,
            peer_discovery: None,
        }
    }

    /// Set the scheduler configuration.
    pub fn config(mut self, config: P2PConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set the connection manager.
    pub fn connection_manager(mut self, manager: Arc<ConnectionManager>) -> Self {
        self.connection_manager = Some(manager);
        self
    }

    /// Set the event publisher.
    pub fn event_publisher(mut self, publisher: Arc<dyn NetworkEventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set the relay manager for periodic inventory flush.
    pub fn relay_manager(mut self, relay_manager: Arc<RelayManager>) -> Self {
        self.relay_manager = Some(relay_manager);
        self
    }

    /// Set an optional peer discovery source.
    pub fn peer_discovery(mut self, discovery: Arc<dyn PeerDiscovery>) -> Self {
        self.peer_discovery = Some(discovery);
        self
    }

    /// Build the scheduler.
    pub fn build(self) -> P2PResult<NetworkScheduler> {
        let config = self
            .config
            .ok_or_else(|| crate::error::P2PError::InvalidConfiguration("missing config".into()))?;
        let connection_manager = self.connection_manager.ok_or_else(|| {
            crate::error::P2PError::InvalidConfiguration("missing connection manager".into())
        })?;
        let event_publisher = self.event_publisher.ok_or_else(|| {
            crate::error::P2PError::InvalidConfiguration("missing event publisher".into())
        })?;

        Ok(NetworkScheduler {
            config,
            connection_manager,
            event_publisher,
            relay_manager: self.relay_manager,
            peer_discovery: self.peer_discovery,
            stop_signal: Arc::new(AtomicBool::new(false)),
        })
    }
}

impl NetworkScheduler {
    /// Start the scheduler in a background task.
    pub fn start(self: Arc<Self>) {
        let heartbeat_interval = self.config.heartbeat_interval;
        let scheduler = Arc::clone(&self);

        tokio::spawn(async move {
            let mut ticker = tokio_interval(heartbeat_interval);
            loop {
                ticker.tick().await;
                if scheduler.stop_signal.load(Ordering::SeqCst) {
                    break;
                }
                let _ = scheduler.tick().await;
            }
        });
    }

    async fn tick(&self) -> P2PResult<()> {
        let ping = P2PMessage::Ping(PingMessage {
            nonce: random(),
            timestamp: current_timestamp(),
        });
        let _ = self.connection_manager.broadcast_message(ping);

        self.event_publisher
            .publish(crate::events::NetworkEvent::SyncStarted {
                peer_id: "scheduler".into(),
            })
            .ok();

        let _ = self
            .connection_manager
            .broadcast_message(P2PMessage::GetAddr);

        if let Some(relay_manager) = &self.relay_manager {
            let _ = relay_manager.flush_relay_queue();
            relay_manager.cleanup_inventory();
        }

        let _ = self.connection_manager.cleanup_idle_peers().await;

        if let Some(discovery) = &self.peer_discovery {
            if let Ok(addresses) = discovery.discover() {
                for address in addresses {
                    let manager = Arc::clone(&self.connection_manager);
                    tokio::spawn(async move { manager.connect_peer(address).await.ok() });
                }
            }
        }

        self.event_publisher
            .publish(crate::events::NetworkEvent::SyncCompleted {
                peer_id: "scheduler".into(),
            })
            .ok();

        Ok(())
    }

    /// Stop the scheduler gracefully.
    pub fn stop(&self) {
        self.stop_signal.store(true, Ordering::SeqCst);
    }
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}
