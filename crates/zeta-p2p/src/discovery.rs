use std::collections::HashSet;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{Arc, RwLock};

use crate::error::{P2PError, P2PResult};

/// Peer discovery abstraction.
pub trait PeerDiscovery: Send + Sync {
    /// Discover remote peer addresses.
    fn discover(&self) -> P2PResult<Vec<SocketAddr>>;
}

/// Static peer discovery using preconfigured bootstrap addresses.
#[derive(Clone, Debug)]
pub struct StaticPeerDiscovery {
    pub peers: Vec<SocketAddr>,
}

impl StaticPeerDiscovery {
    /// Create a static discovery source.
    pub fn new(peers: Vec<SocketAddr>) -> Self {
        Self { peers }
    }
}

impl PeerDiscovery for StaticPeerDiscovery {
    fn discover(&self) -> P2PResult<Vec<SocketAddr>> {
        Ok(self.peers.clone())
    }
}

/// DNS seed discovery using hostnames.
#[derive(Clone, Debug)]
pub struct SeedDiscovery {
    seeds: Vec<String>,
}

impl SeedDiscovery {
    /// Create a DNS seed discovery provider.
    pub fn new(seeds: Vec<String>) -> Self {
        Self { seeds }
    }
}

impl PeerDiscovery for SeedDiscovery {
    fn discover(&self) -> P2PResult<Vec<SocketAddr>> {
        let mut results = Vec::new();
        for seed in &self.seeds {
            let addresses = seed
                .to_socket_addrs()
                .map_err(|err| P2PError::ConnectionFailed(err.to_string()))?;
            results.extend(addresses);
        }
        Ok(results)
    }
}

/// Shared manager for advertised peer addresses.
#[derive(Clone, Debug)]
pub struct AddressManager {
    addresses: Arc<RwLock<HashSet<SocketAddr>>>,
}

impl AddressManager {
    /// Create a new empty address manager.
    pub fn new() -> Self {
        Self {
            addresses: Arc::new(RwLock::new(HashSet::new())),
        }
    }
}

impl Default for AddressManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AddressManager {
    /// Add a peer address to the address book.
    pub fn add_address(&self, address: SocketAddr) {
        if let Ok(mut addresses) = self.addresses.write() {
            addresses.insert(address);
        }
    }

    /// Add multiple peer addresses to the address book.
    pub fn add_addresses(&self, addresses: Vec<SocketAddr>) {
        if let Ok(mut book) = self.addresses.write() {
            for address in addresses {
                book.insert(address);
            }
        }
    }

    /// Return all known peer addresses.
    pub fn all_addresses(&self) -> Vec<SocketAddr> {
        self.addresses
            .read()
            .map(|addresses| addresses.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl PeerDiscovery for AddressManager {
    fn discover(&self) -> P2PResult<Vec<SocketAddr>> {
        Ok(self.all_addresses())
    }
}

/// Alias for DNS seed discovery provider.
pub type DnsSeeder = SeedDiscovery;

/// Peer exchange service backed by an address manager.
#[derive(Clone, Debug)]
pub struct PeerExchange {
    manager: AddressManager,
}

impl PeerExchange {
    /// Create a new peer exchange service.
    pub fn new(manager: AddressManager) -> Self {
        Self { manager }
    }
}

impl PeerDiscovery for PeerExchange {
    fn discover(&self) -> P2PResult<Vec<SocketAddr>> {
        self.manager.discover()
    }
}
