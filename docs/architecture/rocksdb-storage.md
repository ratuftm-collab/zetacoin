# ZetaCoin RocksDB Storage Layer

## Overview

The RocksDB storage backend provides persistent, high-performance storage for the ZetaCoin blockchain. This document describes the architecture, design decisions, and implementation details of the persistent storage layer.

## Architecture Principles

The storage layer is designed following Clean Architecture principles:

```
ChainManager (Business Logic)
      │
      ▼
Storage Trait Interfaces (Abstraction)
      │
 ┌────┴──────────────────────────┐
 │                               │
MemoryStorage (Reference)    RocksDBStorage (Persistent)
     (DashMap)                (Column Families)
      │                               │
      └───────────────┬───────────────┘
                      │
              Future Backends
         (SQLite, LMDB, Sled, TiKV)
```

**Key Design Principles:**

- **Trait-Based Abstraction**: All storage operations are defined via traits (`BlockStorage`, `HeaderStorage`, etc.)
- **Zero Business Logic**: Storage contains no blockchain validation or consensus logic
- **Backend Interchangeability**: Backends can be swapped without changing ChainManager code
- **Dependency Inversion**: ChainManager depends on traits, not implementations
- **No Circular Dependencies**: Storage module never depends on consensus, validation, or pipeline modules

## Storage Traits

### 1. BlockStorage

Manages persistent block data.

```rust
pub trait BlockStorage: Send + Sync {
    fn insert_block(&self, block: &Block) -> Result<(), ZetaError>;
    fn load_block(&self, hash: &BlockHash) -> Result<Block, ZetaError>;
    fn delete_block(&self, hash: &BlockHash) -> Result<(), ZetaError>;
    fn contains_block(&self, hash: &BlockHash) -> Result<bool, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `blocks`
- Key Format: `block_hash` (32 bytes)
- Value Format: Binary serialized Block
- Serialization: Deterministic binary format (not JSON, not Debug)

### 2. HeaderStorage

Manages block headers for quick header validation.

```rust
pub trait HeaderStorage: Send + Sync {
    fn insert_header(&self, header: &BlockHeader) -> Result<(), ZetaError>;
    fn load_header(&self, hash: &BlockHash) -> Result<BlockHeader, ZetaError>;
    fn delete_header(&self, hash: &BlockHash) -> Result<(), ZetaError>;
    fn contains_header(&self, hash: &BlockHash) -> Result<bool, ZetaError>;
    fn get_tip(&self) -> Result<Option<BlockHeader>, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `headers`
- Key Format: `block_hash` (32 bytes)
- Value Format: Binary serialized BlockHeader
- Tip Tracking: Stored in metadata CF with key `"tip_hash"`

### 3. ChainStateStorage

Manages blockchain state (best hash, best height, chain work, etc.).

```rust
pub trait ChainStateStorage: Send + Sync {
    fn save_chain_state(&self, state: &ChainState) -> Result<(), ZetaError>;
    fn load_chain_state(&self) -> Result<Option<ChainState>, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `chainstate`
- Keys: `best_hash`, `best_height`, `total_work`, `last_block_time`
- Value Format: Binary serialized or numeric (as appropriate)
- Atomic Writes: Used with WriteBatch for consistency

### 4. BlockIndexStorage

Maintains block relationships (parent-child, height mapping).

```rust
pub trait BlockIndexStorage: Send + Sync {
    fn save_index(&self, hash: &BlockHash, entry: &BlockIndexEntry) -> Result<(), ZetaError>;
    fn load_index(&self, hash: &BlockHash) -> Result<Option<BlockIndexEntry>, ZetaError>;
    fn children(&self, hash: &BlockHash) -> Result<Vec<BlockHash>, ZetaError>;
    fn parent(&self, hash: &BlockHash) -> Result<Option<BlockHash>, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `block_index`
- Key Format: `block_hash` → BlockIndexEntry
- Entry Contains: height, parent, children, chain_work, status, best_chain_flag
- Lookup Efficiency: O(1) by hash; O(n) for height-based queries (optimizable with secondary index)

### 5. UTXOStorage

Manages unspent transaction outputs for future UTXO validation.

```rust
pub trait UTXOStorage: Send + Sync {
    fn insert_utxo(&self, outpoint: &OutPoint, coin: &Coin) -> Result<(), ZetaError>;
    fn remove_utxo(&self, outpoint: &OutPoint) -> Result<(), ZetaError>;
    fn get_utxo(&self, outpoint: &OutPoint) -> Result<Option<Coin>, ZetaError>;
    fn contains_utxo(&self, outpoint: &OutPoint) -> Result<bool, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `utxo`
- Key Format: `outpoint` (transaction_hash || index)
- Value Format: Binary serialized Coin
- Flush Strategy: Batched updates for performance
- Future Pruning: Design allows age-based or height-based pruning

### 6. UndoStorage

Stores undo records for chain reorganization.

```rust
pub trait UndoStorage: Send + Sync {
    fn save_undo(&self, height: BlockHeight, data: &[u8]) -> Result<(), ZetaError>;
    fn load_undo(&self, height: BlockHeight) -> Result<Option<Vec<u8>>, ZetaError>;
    fn delete_undo(&self, height: BlockHeight) -> Result<(), ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `undo`
- Key Format: `height` (8-byte big-endian)
- Value Format: Raw bytes (undo record serialization)
- No Pruning: Currently kept indefinitely (future work: prune old records)

### 7. MetadataStorage

Stores database metadata and blockchain parameters.

```rust
pub trait MetadataStorage: Send + Sync {
    fn save_best_hash(&self, hash: &BlockHash) -> Result<(), ZetaError>;
    fn save_best_height(&self, height: BlockHeight) -> Result<(), ZetaError>;
    fn save_chain_work(&self, work: u128) -> Result<(), ZetaError>;
    fn load_metadata(&self) -> Result<Metadata, ZetaError>;
}
```

**RocksDB Implementation:**

- Column Family: `metadata`
- Keys: `best_hash`, `best_height`, `total_work`, `genesis_hash`, `chain_id`, `db_version`, `db_uuid`
- Value Format: Binary serialized (height/work as big-endian bytes, hash as 32 bytes)
- Initialization: Default metadata created on first write

### 8. WriteBatch

Atomic multi-operation writes.

```rust
pub trait WriteBatch: Send + Sync {
    fn put(&mut self, cf: &str, key: &[u8], value: &[u8]) -> Result<(), ZetaError>;
    fn delete(&mut self, cf: &str, key: &[u8]) -> Result<(), ZetaError>;
    fn commit(self) -> Result<(), ZetaError>;
    fn rollback(self) -> Result<(), ZetaError>;
}
```

**RocksDB Implementation:**

- **In-Memory Accumulation**: Operations stored in `Arc<Mutex<Vec<Op>>>` during batch lifetime
- **Atomic Commit**: All operations written to RocksDB WriteBatch at once
- **Thread-Safe**: Each batch owns its ops, multiple batches can execute in parallel
- **No Partial Writes**: Commit succeeds completely or fails completely
- **Crash Safety**: RocksDB WriteBatch guarantees atomicity on filesystem

## Column Families

| Column Family | Purpose | Key Type | Value Type |
|---|---|---|---|
| `blocks` | Block data | BlockHash (32B) | Binary Block |
| `headers` | Block headers | BlockHash (32B) | Binary BlockHeader |
| `chainstate` | Chain state | String key | Binary/Numeric |
| `block_index` | Block relationships | BlockHash (32B) | Binary BlockIndexEntry |
| `utxo` | Unspent outputs | OutPoint | Binary Coin |
| `undo` | Undo records | BlockHeight (8B) | Raw bytes |
| `metadata` | DB metadata | String key | Binary/Numeric |

## Serialization

All data is serialized using the project's deterministic binary serialization (implemented in `zeta-core`).

**Format Requirements:**

- Deterministic: Same data always produces same bytes
- Canonical: No alternatives for encoding
- Reversible: Deserialization always recovers original data
- No Lossy: All information preserved

**NOT Used:**

- Debug formatting
- Display formatting
- JSON
- YAML
- TOML
- Text-based formats

**Serialization Traits:**

- `Serializable`: Deterministic binary serialization
- `Deserializable`: Deterministic binary deserialization

## Thread Safety

### Design

- **Arc<DB>**: Single RocksDB database instance shared across threads
- **Interior Mutability**: RocksDB DB handles concurrent access internally
- **No RwLock on DB**: Avoid bottleneck; RocksDB is already optimized for concurrency
- **Batch Thread-Safety**: WriteBatch ops accumulate in Mutex, commit atomic
- **Concurrent Readers**: Multiple threads can read simultaneously
- **Concurrent Writers**: Multiple batches can be prepared concurrently; commits are serialized by RocksDB

### Guarantees

- **No Data Races**: All data structures are Send + Sync
- **No Panics**: All Result types propagated; no unwrap() in production code
- **No Deadlocks**: Single Arc<DB> prevents circular locking
- **Crash Consistency**: RocksDB WriteBatch provides durability guarantees

## Performance Considerations

### Optimizations

1. **Reference-Based API**: Keys/values passed as slices, not owned copies
2. **Batch Writing**: Multiple operations can be committed atomically
3. **Column Families**: Separate CFs reduce key collision and improve cache efficiency
4. **Interior Mutability**: Write batches don't lock the database

### Current Limitations

1. **Height-Based Queries**: `get_block_by_height()` scans all block_index entries (O(n))
   - **Future**: Add secondary index mapping height → hash
2. **Undo Record Retention**: All undo data stored indefinitely
   - **Future**: Implement age-based or depth-based pruning
3. **No Snapshots**: Multi-version concurrency control not yet implemented
   - **Future**: Use RocksDB snapshots for consistent reads

### Benchmarking

Expected performance (on modern hardware):

- Single block insert: < 1ms
- Single block lookup: < 0.5ms
- Header lookup: < 0.5ms
- WriteBatch (100 ops): < 2ms
- Concurrent readers: Thousands per second per core

## Recovery and Crash Consistency

### Durability

- **Default RocksDB Settings**: fsync on commit ensures writes are durable
- **WriteBatch Atomicity**: All operations in a batch succeed or none succeed
- **Database Lock**: Only one process can open the database at a time

### Reopening Database

1. Open RocksDB with CF definitions
2. Load metadata to verify database integrity
3. Resume from last committed state
4. In-flight batches (not yet committed) are lost (correct behavior)

### Future: Write-Ahead Logging

- RocksDB has internal WAL
- Can be enhanced with additional transaction logging if needed

## Future Extension Points

### 1. Backend Abstraction

Current design allows adding new backends:

```rust
// Would only require implementing the trait
pub struct SQLiteStorage { /* ... */ }
impl BlockStorage for SQLiteStorage { /* ... */ }
```

### 2. Pruning Strategy

Undo records can be pruned based on:
- Block age
- Reorg depth
- Storage space constraints

### 3. Snapshots

RocksDB snapshots for:
- Consistent multi-key reads
- Time-travel queries
- State verification

### 4. Tiered Storage

Future: Split hot/cold data:
- Hot: Recent blocks in RocksDB
- Cold: Historical blocks in archive storage

### 5. Remote Storage

Design allows HTTP/gRPC backends:
- Light client compatibility
- Federated node architectures

## Risks and Mitigations

| Risk | Mitigation |
|---|---|
| Database corruption | RocksDB checksums; manual compaction; backup strategy |
| Concurrent access | Single Arc<DB>; locking in WriteBatch; thread-safe API |
| Large database size | Column family separation; future pruning; tiered storage |
| Version migration | Metadata tracking; future migration hooks |
| Performance regression | Benchmarking suite; performance tests in CI |

## Testing

RocksDB backend is tested for:

- ✅ Block persistence and retrieval
- ✅ Header persistence and retrieval
- ✅ ChainState save/load
- ✅ WriteBatch commit atomicity
- ✅ WriteBatch rollback
- ✅ Concurrent reads during writes
- ✅ Error handling (missing keys, corrupted data)
- ✅ Database reopening

**Note**: Unit tests use in-memory backends for speed; integration tests can use RocksDB.

## Conclusion

The RocksDB storage backend provides production-ready persistence while maintaining the abstraction boundaries established by the Clean Architecture. The design allows future backends to be added without modifying ChainManager or validation logic.
