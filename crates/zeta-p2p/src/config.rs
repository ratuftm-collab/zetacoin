use std::net::SocketAddr;
use std::time::Duration;

use zeta_common::network::Network;

use crate::error::{P2PError, P2PResult};

/// Network configuration for the P2P service.
#[derive(Clone, Debug)]
pub struct P2PConfig {
    pub network: Network,
    pub listen_address: SocketAddr,
    pub max_peers: usize,
    pub max_inbound_peers: usize,
    pub max_outbound_peers: usize,
    pub handshake_timeout: Duration,
    pub idle_timeout: Duration,
    pub heartbeat_interval: Duration,
    pub peer_retry_interval: Duration,
    pub bootstrap_peers: Vec<SocketAddr>,
    pub user_agent: String,
    pub protocol_version: u32,
    pub services: u64,
    pub genesis_hash: [u8; 32],
    pub max_message_size: usize,
}

impl Default for P2PConfig {
    fn default() -> Self {
        Self {
            network: Network::Devnet,
            listen_address: "127.0.0.1:8333"
                .parse()
                .expect("default peer address is valid"),
            max_peers: 16,
            max_inbound_peers: 8,
            max_outbound_peers: 8,
            handshake_timeout: Duration::from_secs(15),
            idle_timeout: Duration::from_secs(120),
            heartbeat_interval: Duration::from_secs(30),
            peer_retry_interval: Duration::from_secs(10),
            bootstrap_peers: Vec::new(),
            user_agent: "ZetaCoin/0.1.0-alpha".to_string(),
            protocol_version: 1,
            services: 0,
            genesis_hash: [0u8; 32],
            max_message_size: 4 * 1024 * 1024,
        }
    }
}

/// Builder for [`P2PConfig`].
#[derive(Debug)]
pub struct P2PConfigBuilder {
    config: P2PConfig,
}

impl Default for P2PConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl P2PConfigBuilder {
    /// Create a new builder using default values.
    pub fn new() -> Self {
        Self {
            config: P2PConfig::default(),
        }
    }

    /// Set the intended network.
    pub fn network(mut self, network: Network) -> Self {
        self.config.network = network;
        self
    }

    /// Set the address the P2P listener binds to.
    pub fn listen_address(mut self, address: SocketAddr) -> Self {
        self.config.listen_address = address;
        self
    }

    /// Set the maximum number of peers.
    pub fn max_peers(mut self, max_peers: usize) -> Self {
        self.config.max_peers = max_peers;
        self
    }

    /// Set the inbound peer limit.
    pub fn max_inbound_peers(mut self, max_inbound_peers: usize) -> Self {
        self.config.max_inbound_peers = max_inbound_peers;
        self
    }

    /// Set the outbound peer limit.
    pub fn max_outbound_peers(mut self, max_outbound_peers: usize) -> Self {
        self.config.max_outbound_peers = max_outbound_peers;
        self
    }

    /// Set the handshake timeout.
    pub fn handshake_timeout(mut self, timeout: Duration) -> Self {
        self.config.handshake_timeout = timeout;
        self
    }

    /// Set the idle timeout.
    pub fn idle_timeout(mut self, timeout: Duration) -> Self {
        self.config.idle_timeout = timeout;
        self
    }

    /// Set the heartbeat interval between automatic pings.
    pub fn heartbeat_interval(mut self, interval: Duration) -> Self {
        self.config.heartbeat_interval = interval;
        self
    }

    /// Set the retry interval for outbound peer reconnection.
    pub fn peer_retry_interval(mut self, interval: Duration) -> Self {
        self.config.peer_retry_interval = interval;
        self
    }

    /// Set the bootstrap peers to connect to on startup.
    pub fn bootstrap_peers(mut self, peers: Vec<SocketAddr>) -> Self {
        self.config.bootstrap_peers = peers;
        self
    }

    /// Set the user agent string advertised during handshake.
    pub fn user_agent<S: Into<String>>(mut self, user_agent: S) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Set the protocol version advertised in handshake.
    pub fn protocol_version(mut self, version: u32) -> Self {
        self.config.protocol_version = version;
        self
    }

    /// Set the supported service flags advertised in handshake.
    pub fn services(mut self, services: u64) -> Self {
        self.config.services = services;
        self
    }

    /// Set the expected genesis hash for handshake verification.
    pub fn genesis_hash(mut self, genesis_hash: [u8; 32]) -> Self {
        self.config.genesis_hash = genesis_hash;
        self
    }

    /// Set the maximum permitted message size in bytes.
    pub fn max_message_size(mut self, max_message_size: usize) -> Self {
        self.config.max_message_size = max_message_size;
        self
    }

    /// Build the finalized P2P configuration.
    pub fn build(self) -> P2PResult<P2PConfig> {
        if self.config.max_peers == 0 {
            return Err(P2PError::InvalidConfiguration(
                "max_peers must be greater than zero".into(),
            ));
        }

        if self.config.max_inbound_peers == 0 || self.config.max_outbound_peers == 0 {
            return Err(P2PError::InvalidConfiguration(
                "inbound and outbound peer limits must be greater than zero".into(),
            ));
        }

        if self.config.handshake_timeout.is_zero() {
            return Err(P2PError::InvalidConfiguration(
                "handshake timeout must be non-zero".into(),
            ));
        }

        if self.config.max_message_size < 1024 {
            return Err(P2PError::InvalidConfiguration(
                "max_message_size must be at least 1024 bytes".into(),
            ));
        }

        Ok(self.config)
    }
}
