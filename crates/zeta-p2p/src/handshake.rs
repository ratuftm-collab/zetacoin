use rand::random;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::P2PConfig;
use crate::error::{P2PError, P2PResult};
use crate::message::{VersionMessage, WireHash};
use crate::types::ServiceFlags;
use zeta_common::network::Network;

/// Outcome of a completed handshake.
pub struct HandshakeOutcome {
    pub peer_chain_id: u8,
    pub peer_services: ServiceFlags,
    pub peer_user_agent: String,
    pub peer_timestamp: u64,
}

/// Build a local version handshake message from the current configuration.
pub fn build_local_version(config: &P2PConfig) -> VersionMessage {
    VersionMessage {
        protocol_version: config.protocol_version,
        network_magic: config.network.magic(),
        chain_id: match config.network {
            Network::Mainnet => 0,
            Network::Testnet => 1,
            Network::Devnet => 2,
        },
        services: ServiceFlags(config.services),
        user_agent: config.user_agent.clone(),
        timestamp: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default(),
        genesis_hash: WireHash(config.genesis_hash),
        nonce: random(),
    }
}

/// Verify a remote version handshake message.
pub fn verify_remote_version(config: &P2PConfig, remote: &VersionMessage) -> P2PResult<()> {
    if remote.network_magic != config.network.magic() {
        return Err(P2PError::HandshakeFailed("network magic mismatch".into()));
    }

    let expected_chain = match config.network {
        Network::Mainnet => 0,
        Network::Testnet => 1,
        Network::Devnet => 2,
    };

    if remote.chain_id != expected_chain {
        return Err(P2PError::HandshakeFailed("chain id mismatch".into()));
    }

    if remote.protocol_version != config.protocol_version {
        return Err(P2PError::HandshakeFailed(
            "protocol version mismatch".into(),
        ));
    }

    if remote.genesis_hash != WireHash(config.genesis_hash) {
        return Err(P2PError::HandshakeFailed("genesis hash mismatch".into()));
    }

    let local_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    if remote.timestamp > local_time + 2 * 60 * 60 {
        return Err(P2PError::HandshakeFailed(
            "remote timestamp is too far in the future".into(),
        ));
    }

    Ok(())
}
