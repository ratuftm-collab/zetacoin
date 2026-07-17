use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use crate::config::P2PConfig;
use crate::error::{P2PError, P2PResult};
use crate::types::PeerDirection;

/// Unique peer identifier.
pub type PeerId = String;

/// Peer metadata stored inside the registry.
#[derive(Clone, Debug)]
pub struct PeerInfo {
    pub id: PeerId,
    pub address: SocketAddr,
    pub inbound: bool,
    pub outbound: bool,
    pub score: i32,
    pub trusted: bool,
    pub whitelisted: bool,
    pub banned: bool,
    pub last_seen: SystemTime,
}

impl PeerInfo {
    /// Create a new peer entry.
    pub fn new(
        id: PeerId,
        address: SocketAddr,
        direction: PeerDirection,
        trusted: bool,
        whitelisted: bool,
    ) -> Self {
        let inbound = direction == PeerDirection::Inbound;
        let outbound = direction == PeerDirection::Outbound;

        Self {
            id,
            address,
            inbound,
            outbound,
            score: 0,
            trusted,
            whitelisted,
            banned: false,
            last_seen: SystemTime::now(),
        }
    }

    /// Mark the peer as active now.
    pub fn refresh(&mut self) {
        self.last_seen = SystemTime::now();
    }
}

/// Abstraction for peer lifecycle and policy state.
pub trait PeerManager: Send + Sync {
    fn register_peer(
        &self,
        address: SocketAddr,
        direction: PeerDirection,
        trusted: bool,
        whitelisted: bool,
    ) -> P2PResult<PeerId>;

    fn deregister_peer(&self, peer_id: &PeerId) -> P2PResult<()>;

    fn ban_peer(&self, peer_id: &PeerId, reason: String) -> P2PResult<()>;

    fn unban_peer(&self, peer_id: &PeerId) -> P2PResult<()>;

    fn peers(&self) -> Vec<PeerInfo>;

    fn peer_count(&self) -> usize;

    fn find_peer(&self, peer_id: &PeerId) -> Option<PeerInfo>;

    fn record_score(&self, peer_id: &PeerId, delta: i32) -> P2PResult<()>;

    fn is_banned(&self, peer_id: &PeerId) -> bool;
}

struct RegistryState {
    peers: HashMap<PeerId, PeerInfo>,
    ban_list: HashSet<PeerId>,
    whitelist: HashSet<SocketAddr>,
    trusted: HashSet<SocketAddr>,
    max_peers: usize,
    max_inbound_peers: usize,
    max_outbound_peers: usize,
}

/// In-memory peer registry and scoring controller.
#[derive(Clone)]
pub struct PeerRegistry {
    state: Arc<RwLock<RegistryState>>,
}

impl PeerRegistry {
    /// Create a new registry with limits from the provided configuration.
    pub fn new(config: &P2PConfig) -> Self {
        Self {
            state: Arc::new(RwLock::new(RegistryState {
                peers: HashMap::new(),
                ban_list: HashSet::new(),
                whitelist: HashSet::new(),
                trusted: HashSet::new(),
                max_peers: config.max_peers,
                max_inbound_peers: config.max_inbound_peers,
                max_outbound_peers: config.max_outbound_peers,
            })),
        }
    }

    fn peer_id_for(address: &SocketAddr) -> PeerId {
        address.to_string()
    }

    fn can_accept_peer(state: &RegistryState, direction: PeerDirection) -> bool {
        if state.peers.len() >= state.max_peers {
            return false;
        }

        let count = state
            .peers
            .values()
            .filter(|peer| match direction {
                PeerDirection::Inbound => peer.inbound,
                PeerDirection::Outbound => peer.outbound,
            })
            .count();

        match direction {
            PeerDirection::Inbound => count < state.max_inbound_peers,
            PeerDirection::Outbound => count < state.max_outbound_peers,
        }
    }

    fn evict_peer(state: &mut RegistryState) -> Option<PeerId> {
        state
            .peers
            .iter()
            .filter(|(_, peer)| !peer.trusted && !peer.whitelisted)
            .min_by_key(|(_, peer)| peer.score)
            .map(|(peer_id, _)| peer_id.clone())
    }
}

/// Builder for [`PeerRegistry`].
pub struct PeerManagerBuilder {
    trusted_peers: Vec<SocketAddr>,
    whitelist: Vec<SocketAddr>,
}

impl Default for PeerManagerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PeerManagerBuilder {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            trusted_peers: Vec::new(),
            whitelist: Vec::new(),
        }
    }

    /// Add a trusted peer address.
    pub fn trusted_peer(mut self, address: SocketAddr) -> Self {
        self.trusted_peers.push(address);
        self
    }

    /// Add a whitelisted peer address.
    pub fn whitelist_peer(mut self, address: SocketAddr) -> Self {
        self.whitelist.push(address);
        self
    }

    /// Build a concrete peer registry from the configured values.
    pub fn build(self, config: &P2PConfig) -> P2PResult<PeerRegistry> {
        let registry = PeerRegistry::new(config);
        {
            let mut state = registry.state.write().map_err(|e| {
                P2PError::InternalError(format!("peer registry lock poisoned: {}", e))
            })?;
            for address in self.trusted_peers {
                state.trusted.insert(address);
            }
            for address in self.whitelist {
                state.whitelist.insert(address);
            }
        }
        Ok(registry)
    }
}

impl PeerManager for PeerRegistry {
    fn register_peer(
        &self,
        address: SocketAddr,
        direction: PeerDirection,
        trusted: bool,
        whitelisted: bool,
    ) -> P2PResult<PeerId> {
        let peer_id = Self::peer_id_for(&address);
        let mut state = self
            .state
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;

        if state.ban_list.contains(&peer_id) {
            return Err(P2PError::ProtocolViolation(format!(
                "peer is banned: {}",
                peer_id
            )));
        }

        if state.peers.contains_key(&peer_id) {
            return Err(P2PError::AlreadyConnected(peer_id));
        }

        if !Self::can_accept_peer(&state, direction) {
            return Err(P2PError::MaxPeersReached);
        }

        if state.peers.len() >= state.max_peers {
            if let Some(eviction_candidate) = Self::evict_peer(&mut state) {
                state.peers.remove(&eviction_candidate);
            } else {
                return Err(P2PError::MaxPeersReached);
            }
        }

        let mut peer = PeerInfo::new(peer_id.clone(), address, direction, trusted, whitelisted);
        peer.banned = false;
        state.peers.insert(peer_id.clone(), peer);
        Ok(peer_id)
    }

    fn deregister_peer(&self, peer_id: &PeerId) -> P2PResult<()> {
        let mut state = self
            .state
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;
        state.peers.remove(peer_id);
        Ok(())
    }

    fn ban_peer(&self, peer_id: &PeerId, _reason: String) -> P2PResult<()> {
        let mut state = self
            .state
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;
        if let Some(mut peer) = state.peers.remove(peer_id) {
            peer.banned = true;
            state.ban_list.insert(peer_id.clone());
        } else {
            state.ban_list.insert(peer_id.clone());
        }
        Ok(())
    }

    fn unban_peer(&self, peer_id: &PeerId) -> P2PResult<()> {
        let mut state = self
            .state
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;
        state.ban_list.remove(peer_id);
        Ok(())
    }

    fn peers(&self) -> Vec<PeerInfo> {
        let state = match self.state.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.peers.values().cloned().collect()
    }

    fn peer_count(&self) -> usize {
        let state = match self.state.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.peers.len()
    }

    fn find_peer(&self, peer_id: &PeerId) -> Option<PeerInfo> {
        let state = self.state.read().ok()?;
        state.peers.get(peer_id).cloned()
    }

    fn record_score(&self, peer_id: &PeerId, delta: i32) -> P2PResult<()> {
        let mut state = self
            .state
            .write()
            .map_err(|e| P2PError::InternalError(e.to_string()))?;
        if let Some(peer) = state.peers.get_mut(peer_id) {
            peer.score = peer.score.saturating_add(delta);
            peer.refresh();
            Ok(())
        } else {
            Err(P2PError::PeerNotFound(peer_id.clone()))
        }
    }

    fn is_banned(&self, peer_id: &PeerId) -> bool {
        let state = self.state.read().expect("peer registry lock poisoned");
        state.ban_list.contains(peer_id)
    }
}
