use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use bincode::config::standard;
use bincode::serde::{decode_from_slice, encode_to_vec};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::timeout;

use crate::config::P2PConfig;
use crate::error::{P2PError, P2PResult};
use crate::events::{NetworkEvent, NetworkEventPublisher};
use crate::handshake::{build_local_version, verify_remote_version};
use crate::message::{NetworkEnvelope, P2PMessage};
use crate::metrics::NetworkMetrics;
use crate::peer::{PeerId, PeerManager};
use crate::types::PeerDirection;

/// Message handler abstraction for inbound wire messages.
pub trait MessageHandler: Send + Sync {
    /// Handle an inbound message from the specified peer.
    fn handle_message(&self, peer_id: &PeerId, message: P2PMessage) -> P2PResult<()>;
}

#[allow(dead_code)]
struct ConnectionHandle {
    pub peer_id: PeerId,
    pub address: SocketAddr,
    pub sender: UnboundedSender<NetworkEnvelope>,
    pub last_activity: Arc<AtomicU64>,
}

/// Builder for [`ConnectionManager`].
pub struct ConnectionManagerBuilder {
    config: Option<P2PConfig>,
    peer_manager: Option<Arc<dyn PeerManager>>,
    message_handler: Option<Arc<dyn MessageHandler>>,
    event_publisher: Option<Arc<dyn NetworkEventPublisher>>,
    metrics: Option<Arc<dyn NetworkMetrics>>,
}

impl Default for ConnectionManagerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionManagerBuilder {
    /// Create a new connection manager builder.
    pub fn new() -> Self {
        Self {
            config: None,
            peer_manager: None,
            message_handler: None,
            event_publisher: None,
            metrics: None,
        }
    }

    /// Set the P2P configuration.
    pub fn config(mut self, config: P2PConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set the peer manager implementation.
    pub fn peer_manager(mut self, peer_manager: Arc<dyn PeerManager>) -> Self {
        self.peer_manager = Some(peer_manager);
        self
    }

    /// Set the message handler implementation.
    pub fn message_handler(mut self, message_handler: Arc<dyn MessageHandler>) -> Self {
        self.message_handler = Some(message_handler);
        self
    }

    /// Set the event publisher implementation.
    pub fn event_publisher(mut self, publisher: Arc<dyn NetworkEventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set the metrics implementation.
    pub fn metrics(mut self, metrics: Arc<dyn NetworkMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the connection manager from the configured dependencies.
    pub fn build(self) -> P2PResult<ConnectionManager> {
        let config = self
            .config
            .ok_or_else(|| P2PError::InvalidConfiguration("missing config".into()))?;
        let peer_manager = self
            .peer_manager
            .ok_or_else(|| P2PError::InvalidConfiguration("missing peer manager".into()))?;
        let message_handler = self
            .message_handler
            .ok_or_else(|| P2PError::InvalidConfiguration("missing message handler".into()))?;
        let event_publisher = self
            .event_publisher
            .ok_or_else(|| P2PError::InvalidConfiguration("missing event publisher".into()))?;
        let metrics = self
            .metrics
            .unwrap_or_else(|| Arc::new(crate::metrics::NoOpNetworkMetrics));

        Ok(ConnectionManager {
            config,
            peer_manager,
            message_handler,
            event_publisher,
            metrics,
            connections: Arc::new(RwLock::new(HashMap::new())),
            stop_signal: Arc::new(AtomicBool::new(false)),
            listener_handle: Arc::new(RwLock::new(None)),
        })
    }
}

/// Manages TCP peer connections and wire protocol framing.
pub struct ConnectionManager {
    config: P2PConfig,
    peer_manager: Arc<dyn PeerManager>,
    message_handler: Arc<dyn MessageHandler>,
    event_publisher: Arc<dyn NetworkEventPublisher>,
    metrics: Arc<dyn NetworkMetrics>,
    connections: Arc<RwLock<HashMap<PeerId, ConnectionHandle>>>,
    stop_signal: Arc<AtomicBool>,
    listener_handle: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
}

impl ConnectionManager {
    /// Create a builder for [`ConnectionManager`].
    pub fn builder() -> ConnectionManagerBuilder {
        ConnectionManagerBuilder::new()
    }

    /// Start listening for inbound connections and begin bootstrap.
    pub async fn start(self: Arc<Self>) -> P2PResult<()> {
        let listener = TcpListener::bind(self.config.listen_address)
            .await
            .map_err(|err| P2PError::ConnectionFailed(err.to_string()))?;

        let manager = Arc::clone(&self);
        let handle = tokio::spawn(async move {
            let _ = manager.accept_loop(listener).await;
        });

        *self
            .listener_handle
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))? = Some(handle);

        let bootstrap_manager = Arc::clone(&self);
        tokio::spawn(async move {
            let _ = bootstrap_manager.bootstrap_loop().await;
        });

        Ok(())
    }

    async fn accept_loop(self: Arc<Self>, listener: TcpListener) -> P2PResult<()> {
        loop {
            if self.stop_signal.load(Ordering::SeqCst) {
                break;
            }

            let (stream, address) = match listener.accept().await {
                Ok(pair) => pair,
                Err(err) => {
                    self.event_publisher
                        .publish(NetworkEvent::PeerMisbehaving {
                            peer_id: "listener".into(),
                            reason: format!("accept failed: {}", err),
                        })
                        .ok();
                    continue;
                }
            };

            let manager = Arc::clone(&self);
            tokio::spawn(async move {
                let _ = manager
                    .handle_connection(stream, address, PeerDirection::Inbound)
                    .await;
            });
        }

        Ok(())
    }

    async fn bootstrap_loop(self: Arc<Self>) -> P2PResult<()> {
        let mut interval = tokio::time::interval(self.config.peer_retry_interval);
        while !self.stop_signal.load(Ordering::SeqCst) {
            interval.tick().await;
            for address in &self.config.bootstrap_peers {
                let peer_id = address.to_string();
                if self.peer_manager.is_banned(&peer_id) {
                    continue;
                }

                if self
                    .connections
                    .read()
                    .map(|map| map.contains_key(&peer_id))
                    .unwrap_or(false)
                {
                    continue;
                }

                let manager = Arc::clone(&self);
                let address = *address;
                tokio::spawn(async move {
                    let _ = manager.connect_peer(address).await;
                });
            }
        }

        Ok(())
    }

    async fn handle_connection(
        self: Arc<Self>,
        stream: TcpStream,
        address: SocketAddr,
        direction: PeerDirection,
    ) -> P2PResult<()> {
        let outcome = timeout(
            self.config.handshake_timeout,
            Arc::clone(&self).perform_handshake(stream, address, direction),
        )
        .await;
        let _peer_id = match outcome {
            Ok(Ok(peer_id)) => peer_id,
            Ok(Err(err)) => {
                self.event_publisher
                    .publish(NetworkEvent::PeerMisbehaving {
                        peer_id: address.to_string(),
                        reason: err.to_string(),
                    })
                    .ok();
                return Err(err);
            }
            Err(_) => {
                let err = P2PError::HandshakeFailed("handshake timed out".into());
                self.event_publisher
                    .publish(NetworkEvent::PeerMisbehaving {
                        peer_id: address.to_string(),
                        reason: err.to_string(),
                    })
                    .ok();
                return Err(err);
            }
        };

        Ok(())
    }

    async fn perform_handshake(
        self: Arc<Self>,
        stream: TcpStream,
        address: SocketAddr,
        direction: PeerDirection,
    ) -> P2PResult<PeerId> {
        let local_version = build_local_version(&self.config);
        let local_envelope = NetworkEnvelope {
            magic: self.config.network.magic(),
            payload: P2PMessage::Version(local_version.clone()),
        };

        let (mut reader, mut writer) = stream.into_split();
        Self::write_envelope(&mut writer, &local_envelope).await?;

        let remote_envelope =
            Self::read_envelope(&mut reader, self.config.max_message_size).await?;
        let remote_version = match remote_envelope.payload {
            P2PMessage::Version(version) => version,
            _ => {
                return Err(P2PError::HandshakeFailed("expected version message".into()));
            }
        };

        verify_remote_version(&self.config, &remote_version)?;

        let verack_envelope = NetworkEnvelope {
            magic: self.config.network.magic(),
            payload: P2PMessage::VerAck,
        };
        Self::write_envelope(&mut writer, &verack_envelope).await?;

        let acknowledgment = Self::read_envelope(&mut reader, self.config.max_message_size).await?;
        if !matches!(acknowledgment.payload, P2PMessage::VerAck) {
            return Err(P2PError::HandshakeFailed("expected verack message".into()));
        }

        let peer_id = address.to_string();
        let trusted = self
            .peer_manager
            .find_peer(&peer_id)
            .map(|peer| peer.trusted)
            .unwrap_or(false);
        let whitelisted = self
            .peer_manager
            .find_peer(&peer_id)
            .map(|peer| peer.whitelisted)
            .unwrap_or(false);

        self.peer_manager
            .register_peer(address, direction, trusted, whitelisted)?;

        self.event_publisher
            .publish(NetworkEvent::PeerConnected {
                peer_id: peer_id.clone(),
            })
            .ok();

        self.metrics.record_peer_connected();

        let (tx, rx) = mpsc::unbounded_channel();
        let last_activity = Arc::new(AtomicU64::new(current_timestamp()));
        let handle = ConnectionHandle {
            peer_id: peer_id.clone(),
            address,
            sender: tx,
            last_activity: Arc::clone(&last_activity),
        };

        self.connections
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?
            .insert(peer_id.clone(), handle);

        let writer_peer_id = peer_id.clone();
        let reader_peer_id = peer_id.clone();

        let manager = Arc::clone(&self);
        tokio::spawn(async move {
            manager.writer_loop(writer_peer_id, writer, rx).await.ok();
        });

        let manager = Arc::clone(&self);
        tokio::spawn(async move {
            manager.reader_loop(reader_peer_id, &mut reader).await.ok();
        });

        Ok(peer_id)
    }

    async fn writer_loop(
        &self,
        peer_id: PeerId,
        mut writer: tokio::net::tcp::OwnedWriteHalf,
        mut receiver: UnboundedReceiver<NetworkEnvelope>,
    ) -> P2PResult<()> {
        while let Some(envelope) = receiver.recv().await {
            let bytes = encode_to_vec(envelope, standard())?;
            let size = (bytes.len() as u32).to_be_bytes();
            writer.write_all(&size).await?;
            writer.write_all(&bytes).await?;
            self.metrics.record_bytes_sent(bytes.len() + size.len());
            self.event_publisher
                .publish(NetworkEvent::TransactionSent {
                    peer_id: peer_id.clone(),
                    txid: [0u8; 32],
                })
                .ok();
        }

        Ok(())
    }

    async fn reader_loop(
        self: Arc<Self>,
        peer_id: PeerId,
        reader: &mut tokio::net::tcp::OwnedReadHalf,
    ) -> P2PResult<()> {
        loop {
            if self.stop_signal.load(Ordering::SeqCst) {
                break;
            }

            let envelope = Self::read_envelope(reader, self.config.max_message_size).await;
            let envelope = match envelope {
                Ok(envelope) => envelope,
                Err(err) => {
                    self.disconnect_peer(&peer_id).await.ok();
                    return Err(err);
                }
            };

            if let Ok(connections) = self.connections.read() {
                if let Some(handle) = connections.get(&peer_id) {
                    handle
                        .last_activity
                        .store(current_timestamp(), Ordering::SeqCst);
                }
            }

            self.metrics.record_bytes_received(0);
            match envelope.payload {
                P2PMessage::Ping(ping) => {
                    let pong = P2PMessage::Pong(crate::message::PongMessage {
                        nonce: ping.nonce,
                        timestamp: current_timestamp(),
                    });
                    let _ = self.send_message(&peer_id, pong);
                }
                P2PMessage::Pong(pong) => {
                    let latency = current_timestamp().saturating_sub(pong.timestamp);
                    self.metrics.record_ping_latency(latency);
                }
                P2PMessage::Tx(tx) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Tx(tx));
                }
                P2PMessage::Block(block) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Block(block));
                }
                P2PMessage::Headers(headers) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Headers(headers));
                }
                P2PMessage::Inv(inv) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Inv(inv));
                }
                P2PMessage::Addr(addr) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Addr(addr));
                }
                P2PMessage::GetHeaders(request) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::GetHeaders(request));
                }
                P2PMessage::GetData(request) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::GetData(request));
                }
                P2PMessage::Reject(reject) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::Reject(reject));
                }
                P2PMessage::NotFound(not_found) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::NotFound(not_found));
                }
                P2PMessage::FeeFilter(filter) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::FeeFilter(filter));
                }
                P2PMessage::CompactBlock(compact) => {
                    let _ = self
                        .message_handler
                        .handle_message(&peer_id, P2PMessage::CompactBlock(compact));
                }
                P2PMessage::VerAck
                | P2PMessage::Version(_)
                | P2PMessage::GetAddr
                | P2PMessage::SendHeaders => {
                    // Ignore control messages after handshake.
                }
            }

            let _ = self.event_publisher.publish(NetworkEvent::HeadersReceived {
                peer_id: peer_id.clone(),
                count: 0,
            });
        }

        self.disconnect_peer(&peer_id).await?;
        Ok(())
    }

    async fn read_envelope(
        reader: &mut tokio::net::tcp::OwnedReadHalf,
        max_size: usize,
    ) -> P2PResult<NetworkEnvelope> {
        let size = reader.read_u32().await?;
        let size = size as usize;
        if size == 0 || size > max_size {
            return Err(P2PError::ProtocolViolation("invalid message size".into()));
        }

        let mut buffer = vec![0u8; size];
        reader.read_exact(&mut buffer).await?;
        let (envelope, _) = decode_from_slice(&buffer, standard())?;
        Ok(envelope)
    }

    async fn write_envelope(
        writer: &mut tokio::net::tcp::OwnedWriteHalf,
        envelope: &NetworkEnvelope,
    ) -> P2PResult<()> {
        let bytes = encode_to_vec(envelope, standard())?;
        writer
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await?;
        writer.write_all(&bytes).await?;
        Ok(())
    }

    /// Connect to a remote peer.
    pub async fn connect_peer(self: Arc<Self>, address: SocketAddr) -> P2PResult<()> {
        if self.peer_manager.is_banned(&address.to_string()) {
            return Err(P2PError::ProtocolViolation("peer is banned".into()));
        }

        let stream = TcpStream::connect(address).await?;
        let direction = PeerDirection::Outbound;
        self.handle_connection(stream, address, direction).await
    }

    /// Send a message to a connected peer.
    pub fn send_message(&self, peer_id: &PeerId, message: P2PMessage) -> P2PResult<()> {
        let connections = self
            .connections
            .read()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;

        if let Some(handle) = connections.get(peer_id) {
            let envelope = NetworkEnvelope {
                magic: self.config.network.magic(),
                payload: message,
            };
            handle
                .sender
                .send(envelope)
                .map_err(|_| P2PError::TransportError("failed to send message".into()))
        } else {
            Err(P2PError::PeerNotFound(peer_id.clone()))
        }
    }

    /// Broadcast a message to all connected peers.
    pub fn broadcast_message(&self, message: P2PMessage) -> P2PResult<()> {
        let peer_ids: Vec<PeerId> = self
            .connections
            .read()
            .map_err(|e| P2PError::InternalError(e.to_string()))?
            .keys()
            .cloned()
            .collect();

        for peer_id in peer_ids {
            let _ = self.send_message(&peer_id, message.clone());
        }

        Ok(())
    }

    /// Disconnect a peer and clean up its connection state.
    pub async fn disconnect_peer(&self, peer_id: &PeerId) -> P2PResult<()> {
        let handle = {
            let mut connections = self
                .connections
                .write()
                .map_err(|e| P2PError::InternalError(e.to_string()))?;
            connections.remove(peer_id)
        };

        if handle.is_some() {
            self.peer_manager.deregister_peer(peer_id).ok();
            self.event_publisher
                .publish(NetworkEvent::PeerDisconnected {
                    peer_id: peer_id.clone(),
                })
                .ok();
            self.metrics.record_peer_disconnected();
        }

        Ok(())
    }

    /// Returns the list of currently connected peer IDs.
    pub fn connected_peers(&self) -> Vec<PeerId> {
        self.connections
            .read()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Disconnect peers that have been idle past the configured timeout.
    pub async fn cleanup_idle_peers(&self) -> P2PResult<()> {
        let idle_timeout = self.config.idle_timeout;
        let cutoff = current_timestamp().saturating_sub(idle_timeout.as_secs());
        let peers_to_disconnect: Vec<PeerId> = self
            .connections
            .read()
            .map(|connections| {
                connections
                    .values()
                    .filter(|handle| handle.last_activity.load(Ordering::SeqCst) <= cutoff)
                    .map(|handle| handle.peer_id.clone())
                    .collect()
            })
            .unwrap_or_default();

        for peer_id in peers_to_disconnect {
            self.disconnect_peer(&peer_id).await.ok();
        }

        Ok(())
    }

    /// Stop the connection manager and close all active connections.
    pub async fn stop(&self) -> P2PResult<()> {
        self.stop_signal.store(true, Ordering::SeqCst);
        if let Some(handle) = self
            .listener_handle
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?
            .take()
        {
            handle.abort();
        }

        let peer_ids: Vec<PeerId> = self
            .connections
            .write()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();

        for peer_id in peer_ids {
            self.disconnect_peer(&peer_id).await.ok();
        }

        Ok(())
    }
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}
