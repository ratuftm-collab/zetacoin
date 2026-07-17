use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::message::{InventoryType, InventoryVector};

/// Inventory manager for duplicate suppression and relay tracking.
#[derive(Clone)]
pub struct InventoryManager {
    inner: Arc<RwLock<InventoryState>>,
    expiration: Duration,
}

struct InventoryState {
    known: HashMap<InventoryVector, Instant>,
    relay_queue: VecDeque<InventoryVector>,
}

impl Default for InventoryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl InventoryManager {
    /// Create a new inventory manager with a default expiration window.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(InventoryState {
                known: HashMap::new(),
                relay_queue: VecDeque::new(),
            })),
            expiration: Duration::from_secs(300),
        }
    }

    fn lock_state(&self) -> InventoryStateGuard<'_> {
        match self.inner.write() {
            Ok(guard) => InventoryStateGuard::Write(guard),
            Err(poisoned) => InventoryStateGuard::Write(poisoned.into_inner()),
        }
    }

    /// Register an inventory vector and determine whether it is new.
    pub fn register(&self, inventory: InventoryVector) -> bool {
        let mut state = self.lock_state();
        if state.known.contains_key(&inventory) {
            return false;
        }

        state.known.insert(inventory.clone(), Instant::now());
        state.relay_queue.push_back(inventory);
        true
    }

    /// Return all pending inventory entries for relay.
    pub fn drain_relay_queue(&self) -> Vec<InventoryVector> {
        let mut state = self.lock_state();
        state.relay_queue.drain(..).collect()
    }

    /// Return whether the inventory item is already known.
    pub fn is_known(&self, inventory: &InventoryVector) -> bool {
        let state = match self.inner.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.known.contains_key(inventory)
    }

    /// Prune expired inventory entries.
    pub fn prune_expired(&self) {
        let expiration = self.expiration;
        let now = Instant::now();
        let mut state = self.lock_state();
        state
            .known
            .retain(|_, timestamp| now.duration_since(*timestamp) <= expiration);
        let known_keys: HashSet<_> = state.known.keys().cloned().collect();
        state.relay_queue.retain(|inv| known_keys.contains(inv));
    }

    /// Remove all inventory entries of the specified type.
    pub fn prune_by_type(&self, inv_type: InventoryType) {
        let mut state = self.lock_state();
        state.known.retain(|inv, _| inv.inv_type != inv_type);
        state.relay_queue.retain(|inv| inv.inv_type != inv_type);
    }
}

enum InventoryStateGuard<'a> {
    Write(std::sync::RwLockWriteGuard<'a, InventoryState>),
}

impl<'a> std::ops::Deref for InventoryStateGuard<'a> {
    type Target = InventoryState;

    fn deref(&self) -> &Self::Target {
        match self {
            InventoryStateGuard::Write(guard) => guard,
        }
    }
}

impl<'a> std::ops::DerefMut for InventoryStateGuard<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            InventoryStateGuard::Write(guard) => guard,
        }
    }
}
