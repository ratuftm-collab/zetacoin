//! Chain state representation and in-memory storage prototype.
//!
//! ChainState is a lightweight representation of the currently active chain
//! state. It is intentionally detached from any persistent backend and from
//! block contents — it only stores high-level summary fields required by the
//! chain service. A trait-backed storage interface is provided so backends can
//! be substituted later (RocksDB, sled, SQLite, etc.).

use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserializer, Serialize, Serializer};
use std::fmt as stdfmt;

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::network::Network;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::traits::Validate;
use zeta_common::ZetaError;

/// ChainState holds the active chain summary information used by chain
/// services. This type is intentionally small and cloneable so it can be
/// cheaply passed around.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainState {
    /// Network identifier (chain id)
    pub chain_id: Network,
    /// Height of the best (tip) block
    pub best_height: BlockHeight,
    /// Hash of the best (tip) block
    pub best_hash: Hash256,
    /// Total cumulative work of the chain (protocol-specific units)
    pub total_work: u128,
    /// Current difficulty (compact representation)
    pub difficulty: u32,
    /// Timestamp of the last block in the chain
    pub last_block_time: Timestamp,
    /// Genesis block hash for this chain
    pub genesis_hash: Hash256,
}

impl ChainState {
    /// Create a new ChainState. Performs light validation via `validate`.
    pub fn new(
        chain_id: Network,
        best_height: BlockHeight,
        best_hash: Hash256,
        total_work: u128,
        difficulty: u32,
        last_block_time: Timestamp,
        genesis_hash: Hash256,
    ) -> Result<Self> {
        let s = ChainState {
            chain_id,
            best_height,
            best_hash,
            total_work,
            difficulty,
            last_block_time,
            genesis_hash,
        };
        s.validate()?;
        Ok(s)
    }

    /// Helper: check if a Hash256 is all zero bytes
    fn hash_is_zero(h: &Hash256) -> bool {
        h.as_bytes().iter().all(|b| *b == 0u8)
    }
}

// Manual serde implementations to avoid requiring serde derives for Network and
// BlockHeight types which live in zeta-common. We serialize using canonical
// representations: chain_id as u8, height as u64, hashes as hex strings, and
// timestamps as u64 seconds.

impl Serialize for ChainState {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut st = serializer.serialize_struct("ChainState", 7)?;
        let cid_u8 = match self.chain_id {
            Network::Mainnet => 0u8,
            Network::Testnet => 1u8,
            Network::Devnet => 2u8,
        };
        st.serialize_field("chain_id", &cid_u8)?;
        st.serialize_field("best_height", &self.best_height.as_u64())?;
        st.serialize_field("best_hash", &self.best_hash.to_hex())?;
        st.serialize_field("total_work", &self.total_work)?;
        st.serialize_field("difficulty", &self.difficulty)?;
        st.serialize_field("last_block_time", &self.last_block_time.as_secs())?;
        st.serialize_field("genesis_hash", &self.genesis_hash.to_hex())?;
        st.end()
    }
}

struct ChainStateVisitor;

impl<'de> Visitor<'de> for ChainStateVisitor {
    type Value = ChainState;

    fn expecting(&self, f: &mut stdfmt::Formatter) -> stdfmt::Result {
        write!(f, "struct ChainState")
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let mut chain_id: Option<u8> = None;
        let mut best_height: Option<u64> = None;
        let mut best_hash: Option<String> = None;
        let mut total_work: Option<u128> = None;
        let mut difficulty: Option<u32> = None;
        let mut last_block_time: Option<u64> = None;
        let mut genesis_hash: Option<String> = None;

        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "chain_id" => chain_id = Some(map.next_value()?),
                "best_height" => best_height = Some(map.next_value()?),
                "best_hash" => best_hash = Some(map.next_value()?),
                "total_work" => total_work = Some(map.next_value()?),
                "difficulty" => difficulty = Some(map.next_value()?),
                "last_block_time" => last_block_time = Some(map.next_value()?),
                "genesis_hash" => genesis_hash = Some(map.next_value()?),
                other => return Err(de::Error::custom(format!("unexpected field {}", other))),
            }
        }
        let chain_id = chain_id.ok_or_else(|| de::Error::missing_field("chain_id"))?;
        let best_height = best_height.ok_or_else(|| de::Error::missing_field("best_height"))?;
        let best_hash = best_hash.ok_or_else(|| de::Error::missing_field("best_hash"))?;
        let total_work = total_work.ok_or_else(|| de::Error::missing_field("total_work"))?;
        let difficulty = difficulty.ok_or_else(|| de::Error::missing_field("difficulty"))?;
        let last_block_time =
            last_block_time.ok_or_else(|| de::Error::missing_field("last_block_time"))?;
        let genesis_hash = genesis_hash.ok_or_else(|| de::Error::missing_field("genesis_hash"))?;

        let network = match chain_id {
            0 => Network::Mainnet,
            1 => Network::Testnet,
            2 => Network::Devnet,
            other => return Err(de::Error::custom(format!("unknown chain id: {}", other))),
        };
        let best_height = BlockHeight::new(best_height);
        let best_hash = best_hash.parse().map_err(de::Error::custom)?;
        let genesis_hash = genesis_hash.parse().map_err(de::Error::custom)?;
        let ts = Timestamp::from_secs(last_block_time);
        ChainState::new(
            network,
            best_height,
            best_hash,
            total_work,
            difficulty,
            ts,
            genesis_hash,
        )
        .map_err(de::Error::custom)
    }
}

impl<'de> serde::Deserialize<'de> for ChainState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_struct(
            "ChainState",
            &[
                "chain_id",
                "best_height",
                "best_hash",
                "total_work",
                "difficulty",
                "last_block_time",
                "genesis_hash",
            ],
            ChainStateVisitor,
        )
    }
}

impl Validate for ChainState {
    fn validate(&self) -> Result<()> {
        // BlockHeight is unsigned; just ensure it's not absurd (no additional check)
        // Difficulty must be non-zero
        if self.difficulty == 0 {
            return Err(ZetaError::ValidationError(
                "difficulty must be non-zero".into(),
            ));
        }
        // genesis_hash must not be empty (all zeros)
        if Self::hash_is_zero(&self.genesis_hash) {
            return Err(ZetaError::ValidationError(
                "genesis_hash must not be zero".into(),
            ));
        }
        // best_hash must not be zero unless height == 0 (genesis)
        if self.best_height.as_u64() > 0 && Self::hash_is_zero(&self.best_hash) {
            return Err(ZetaError::ValidationError(
                "best_hash must not be zero for non-genesis height".into(),
            ));
        }
        Ok(())
    }
}

/// Storage trait for ChainState. Implementations must be backend-agnostic and
/// thread-safe. The trait uses the shared zeta_common::Result type so all
/// implementations return consistent errors.
pub trait ChainStateStorage: Send + Sync {
    /// Load the current ChainState. Implementations should return an error if
    /// no state exists or if the stored state is invalid.
    fn load(&self) -> Result<ChainState>;

    /// Save / persist the provided state. Implementations may overwrite any
    /// existing state.
    fn save(&self, state: &ChainState) -> Result<()>;

    /// Rollback to the provided height and return the resulting ChainState.
    /// For the in-memory prototype this will adjust the active state to the
    /// provided height; reorganization semantics are left to the future
    /// Fork Manager.
    fn rollback(&self, height: u64) -> Result<ChainState>;
}

/// Memory-backed ChainState storage. This is a prototype implementation that
/// keeps the state in-memory using an `Arc<RwLock<ChainState>>`. It is
/// thread-safe and suitable for unit testing and early integration.
pub struct MemoryChainStateStorage {
    inner: Arc<RwLock<ChainState>>,
}

impl MemoryChainStateStorage {
    /// Create a new MemoryChainStateStorage initialized with the provided
    /// ChainState.
    pub fn new(initial: ChainState) -> Result<Self> {
        initial.validate()?;
        Ok(Self {
            inner: Arc::new(RwLock::new(initial)),
        })
    }

    /// Obtain a read guard to the inner state.
    fn read_guard(&self) -> Result<RwLockReadGuard<'_, ChainState>> {
        self.inner
            .read()
            .map_err(|e| ZetaError::StorageError(format!("rwlock poisoned: {}", e)))
    }

    /// Obtain a write guard to the inner state.
    fn write_guard(&self) -> Result<RwLockWriteGuard<'_, ChainState>> {
        self.inner
            .write()
            .map_err(|e| ZetaError::StorageError(format!("rwlock poisoned: {}", e)))
    }
}

impl ChainStateStorage for MemoryChainStateStorage {
    fn load(&self) -> Result<ChainState> {
        let g = self.read_guard()?;
        // Return a clone of the state (cheap: ChainState is small)
        Ok(g.clone())
    }

    fn save(&self, state: &ChainState) -> Result<()> {
        // Validate before saving
        state.validate()?;
        let mut g = self.write_guard()?;
        // Replace the stored state
        *g = state.clone();
        Ok(())
    }

    fn rollback(&self, height: u64) -> Result<ChainState> {
        let mut g = self.write_guard()?;
        let current = g.best_height.as_u64();
        if height > current {
            return Err(ZetaError::ValidationError(
                "rollback height cannot be greater than current best height".into(),
            ));
        }
        // Prototype behavior: set the best_height to the requested height.
        // More advanced semantics (rewinding best_hash/total_work) are handled
        // by chain reorg logic and storage backends in future steps.
        *g = ChainState {
            best_height: BlockHeight::new(height),
            // keep other fields unchanged except best_hash if rolling to genesis
            best_hash: if height == 0 {
                g.genesis_hash
            } else {
                g.best_hash
            },
            chain_id: g.chain_id,
            total_work: g.total_work,
            difficulty: g.difficulty,
            last_block_time: g.last_block_time,
            genesis_hash: g.genesis_hash,
        };
        Ok(g.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    use zeta_common::hash::Hash256;
    use zeta_common::timestamp::Timestamp;

    fn sample_hash(v: u8) -> Hash256 {
        Hash256::from([v; 32])
    }

    fn sample_state() -> ChainState {
        ChainState::new(
            Network::Devnet,
            BlockHeight::new(1),
            sample_hash(1),
            100u128,
            1u32,
            Timestamp::from_secs(1_600_000_000),
            sample_hash(3), // genesis hash must be non-zero
        )
        .unwrap()
    }

    #[test]
    fn save_and_load() {
        let s = sample_state();
        let store = MemoryChainStateStorage::new(s.clone()).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded, s);
    }

    #[test]
    fn overwrite() {
        let mut s = sample_state();
        let store = MemoryChainStateStorage::new(s.clone()).unwrap();
        s.total_work = 200u128;
        store.save(&s).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.total_work, 200u128);
    }

    #[test]
    fn rollback_ok() {
        let mut s = sample_state();
        s.best_height = BlockHeight::new(10);
        let store = MemoryChainStateStorage::new(s.clone()).unwrap();
        let res = store.rollback(5).unwrap();
        assert_eq!(res.best_height.as_u64(), 5);
    }

    #[test]
    fn rollback_error_too_high() {
        let s = sample_state();
        let store = MemoryChainStateStorage::new(s.clone()).unwrap();
        let err = store.rollback(5).unwrap_err();
        match err {
            ZetaError::ValidationError(_) => {}
            _ => panic!("expected ValidationError"),
        }
    }

    #[test]
    fn concurrent_read() {
        let s = sample_state();
        let store = Arc::new(MemoryChainStateStorage::new(s.clone()).unwrap());
        let mut handles = vec![];
        for _ in 0..4 {
            let st = store.clone();
            handles.push(thread::spawn(move || {
                let l = st.load().unwrap();
                assert_eq!(l.best_height, BlockHeight::new(1));
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn invalid_state_rejected() {
        // difficulty zero is invalid
        let s = ChainState::new(
            Network::Mainnet,
            BlockHeight::new(0),
            sample_hash(2),
            0u128,
            0u32,
            Timestamp::from_secs(0),
            sample_hash(2),
        );
        assert!(s.is_err());
    }
}
