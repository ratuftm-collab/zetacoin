use std::sync::Arc;

use bincode::config::standard;
use bincode::serde::encode_to_vec;
use blake3;

use crate::connection::ConnectionManager;
use crate::error::P2PResult;
use crate::events::{NetworkEvent, NetworkEventPublisher};
use crate::message::{
    InventoryType, InventoryVector, P2PMessage, WireBlock, WireHash, WireTransaction,
};

/// Chain provider abstraction for receiving block announcements.
pub trait ChainProvider: Send + Sync {
    fn accept_block(&self, block: WireBlock) -> P2PResult<()>;
}

/// Mempool provider abstraction for relaying transactions.
pub trait MempoolProvider: Send + Sync {
    fn accept_transaction(&self, transaction: WireTransaction) -> P2PResult<()>;
}

/// Relay manager that tracks inventory and forwards blocks and transactions.
pub struct RelayManager {
    connection_manager: Arc<ConnectionManager>,
    inventory: crate::inventory::InventoryManager,
    event_publisher: Arc<dyn NetworkEventPublisher>,
    chain_provider: Option<Arc<dyn ChainProvider>>,
    mempool_provider: Option<Arc<dyn MempoolProvider>>,
}

impl RelayManager {
    /// Create a new relay manager with optional provider hooks.
    pub fn new(
        connection_manager: Arc<ConnectionManager>,
        event_publisher: Arc<dyn NetworkEventPublisher>,
        chain_provider: Option<Arc<dyn ChainProvider>>,
        mempool_provider: Option<Arc<dyn MempoolProvider>>,
    ) -> Self {
        Self {
            connection_manager,
            inventory: crate::inventory::InventoryManager::new(),
            event_publisher,
            chain_provider,
            mempool_provider,
        }
    }

    /// Flush pending inventory announcements to peers.
    pub fn flush_relay_queue(&self) -> P2PResult<()> {
        let entries = self.inventory.drain_relay_queue();
        if entries.is_empty() {
            return Ok(());
        }

        self.connection_manager
            .broadcast_message(P2PMessage::Inv(entries))
    }

    /// Prune expired inventory entries and maintain cache size.
    pub fn cleanup_inventory(&self) {
        self.inventory.prune_expired();
    }

    /// Relay a transaction to all peers if it is not already known.
    pub fn relay_transaction(&self, transaction: &WireTransaction) -> P2PResult<()> {
        let txid = self.compute_hash(&transaction)?;
        let inv = InventoryVector {
            inv_type: InventoryType::Transaction,
            hash: WireHash(txid),
        };

        if !self.inventory.register(inv.clone()) {
            return Ok(());
        }

        self.event_publisher
            .publish(NetworkEvent::TransactionSent {
                peer_id: "broadcast".into(),
                txid,
            })
            .ok();

        self.connection_manager
            .broadcast_message(P2PMessage::Inv(vec![inv]))?;
        self.connection_manager
            .broadcast_message(P2PMessage::Tx(transaction.clone()))
    }

    /// Relay a block to all peers if it is not already known.
    pub fn relay_block(&self, block: &WireBlock) -> P2PResult<()> {
        let block_hash = self.compute_hash(block)?;
        let inv = InventoryVector {
            inv_type: InventoryType::Block,
            hash: WireHash(block_hash),
        };

        if !self.inventory.register(inv.clone()) {
            return Ok(());
        }

        self.event_publisher
            .publish(NetworkEvent::BlockSent {
                peer_id: "broadcast".into(),
                block_hash,
            })
            .ok();

        self.connection_manager
            .broadcast_message(P2PMessage::Inv(vec![inv]))?;
        self.connection_manager
            .broadcast_message(P2PMessage::Block(block.clone()))
    }

    /// Process an inbound transaction message.
    pub fn handle_transaction(&self, peer_id: &str, transaction: WireTransaction) -> P2PResult<()> {
        let txid = self.compute_hash(&transaction)?;
        let inv = InventoryVector {
            inv_type: InventoryType::Transaction,
            hash: WireHash(txid),
        };

        if self.inventory.is_known(&inv) {
            return Ok(());
        }

        self.inventory.register(inv.clone());
        self.event_publisher
            .publish(NetworkEvent::TransactionReceived {
                peer_id: peer_id.to_string(),
                txid,
            })
            .ok();

        let result = if let Some(provider) = &self.mempool_provider {
            provider.accept_transaction(transaction)
        } else {
            Ok(())
        };

        if result.is_ok() {
            let _ = self
                .connection_manager
                .broadcast_message(P2PMessage::Inv(vec![inv]));
        }

        result
    }

    /// Process an inbound block message.
    pub fn handle_block(&self, peer_id: &str, block: WireBlock) -> P2PResult<()> {
        let block_hash = self.compute_hash(&block)?;
        let inv = InventoryVector {
            inv_type: InventoryType::Block,
            hash: WireHash(block_hash),
        };

        if self.inventory.is_known(&inv) {
            return Ok(());
        }

        self.inventory.register(inv.clone());
        self.event_publisher
            .publish(NetworkEvent::BlockReceived {
                peer_id: peer_id.to_string(),
                block_hash,
            })
            .ok();

        let result = if let Some(provider) = &self.chain_provider {
            provider.accept_block(block)
        } else {
            Ok(())
        };

        if result.is_ok() {
            let _ = self
                .connection_manager
                .broadcast_message(P2PMessage::Inv(vec![inv]));
        }

        result
    }

    fn compute_hash<T: serde::Serialize>(&self, payload: &T) -> P2PResult<[u8; 32]> {
        let bytes = encode_to_vec(payload, standard())?;
        let digest = blake3::hash(&bytes);
        let mut hash = [0u8; 32];
        hash.copy_from_slice(digest.as_bytes());
        Ok(hash)
    }
}
