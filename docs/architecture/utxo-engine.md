# UTXO Engine Architecture

## Overview

The UTXO (Unspent Transaction Output) Engine is the core component responsible for managing unspent coins in the ZetaCoin blockchain. This document describes the layered architecture, design decisions, and extension points for future phases.

## Core Concepts

### Coin

A `Coin` represents a single UTXO with:
- **OutPoint**: Reference to the specific output (transaction hash + index)
- **Amount**: Value of the coin in smallest units
- **Height**: Block height at which the coin was created
- **Coinbase Flag**: Whether the coin is from a coinbase transaction
- **Spent Flag**: Whether the coin has been spent
- **Script**: Locking script defining how the coin can be spent

Coins are deterministically serialized to ensure canonical representation across all nodes.

### OutPoint

An `OutPoint` is a reference to a specific transaction output:
- **txid**: 32-byte transaction hash
- **index**: 4-byte output index

OutPoints are ordered lexicographically, enabling efficient sorting and deduplication.

### Coins Collection

`Coins` represents all outputs from a single transaction, providing:
- O(1) lookup by output index
- Spent/unspent status tracking
- Value aggregation
- Iteration over outputs

## Layered Architecture

```
ChainManager
    │
    ▼
 CoinView (Trait)
    │
    ├─→ UTXOSet
    │   │
    │   ├─→ CoinCache (In-memory)
    │   │
    │   └─→ CoinDatabase (Persistence)
    │       │
    │       └─→ UTXOStorage (Backend trait)
```

### Layer 1: CoinView Trait

**File**: `crates/zeta-chain/src/coin_view.rs`

The `CoinView` trait is the primary abstraction that ChainManager and other components depend on. It defines operations:

- `get_coin(txid, index) -> Option<Coin>`: Retrieve a coin
- `have_coin(txid, index) -> bool`: Check if coin exists and is unspent
- `add_coin(coin) -> Result`: Add a new coin
- `spend_coin(txid, index) -> Result`: Mark a coin as spent
- `remove_coin(txid, index) -> Result`: Remove a coin (for chain reorg)
- `flush() -> Result`: Persist all changes
- `snapshot() -> Box<dyn CoinSnapshot>`: Create consistent snapshot
- `statistics() -> CoinViewStats`: Get performance metrics

**Design Principles**:
- Zero business logic (no validation, script execution, consensus rules)
- Backend-agnostic (works with any storage implementation)
- Thread-safe (implementers must handle concurrency)
- Supports atomic operations via snapshots

### Layer 2: CoinCache

**File**: `crates/zeta-chain/src/coin_cache.rs`

In-memory cache layer providing:
- Fast lookups for frequently accessed coins
- Dirty entry tracking (clean/dirty/deleted states)
- Hit/miss statistics
- Thread-safe access via `Arc<RwLock<>>`

**Design**:
- HashMap indexed by `(txid, index)` tuple
- Statistics tracking (hits, misses, inserts, updates, deletes)
- Prepared for LRU eviction in future phases
- Supports concurrent readers, exclusive writers

**Performance Benefits**:
- Reduces database lookups by caching hot coins
- Tracks dirty entries for efficient batching
- Allows multiple readers to operate concurrently

### Layer 3: CoinDatabase

**File**: `crates/zeta-chain/src/coin_database.rs`

Persistence bridge using the `UTXOStorage` trait:
- Converts between `zeta_block::Coin` (full representation) and `storage::Coin` (minimal representation)
- Validates coins before persisting
- Handles coin lifecycle (save, spend, restore)
- Manages snapshots for atomic operations

**Type Conversion**:
```
zeta_block::Coin (Full)
  ↓ serialize
storage::Coin (Minimal)
  ↓ store
Backend (RocksDB/SQLite/etc)
```

**Note**: Phase 3C.2 will enhance `storage::Coin` to persist full data.

### Layer 4: UTXOSet Manager

**File**: `crates/zeta-chain/src/utxo_set.rs`

High-level manager implementing the full `CoinView` trait:
- Coordinates between cache and database
- Cache-first lookup pattern (check cache, then database)
- Automatic cache population on database hits
- Statistics aggregation

**Workflow**:
1. `get_coin()`: Check cache → miss → load from database → add to cache
2. `add_coin()`: Insert to cache → persist to database
3. `spend_coin()`: Mark spent in cache → mark spent in database
4. `flush()`: Sync cache dirty entries to database

### Layer 5: UTXOStorage Trait

**File**: `crates/zeta-chain/src/storage.rs`

Backend-agnostic storage abstraction:
- `save_coin()`: Persist a coin
- `get_coin()`: Load a coin
- `spend_coin()`: Mark as spent
- `restore_coin()`: Restore spent coin (for reorg)
- `contains()`: Check existence

**Current Implementation**: `MemoryUTXOStorage` using `Arc<RwLock<HashMap>>`

**Future Implementations**:
- RocksDB (Phase 3C.2)
- SQLite
- LMDB
- Sled
- TiKV
- Remote Storage

## Coin Lifecycle

### Creation

1. Transaction output is created in mempool
2. Transaction is included in a block
3. Block is connected to chain
4. `Coin` is created with:
   - `outpoint`: Reference to tx output
   - `amount`: Output value
   - `height`: Current block height
   - `coinbase`: Set to `true` if block reward, `false` otherwise
   - `spent`: Set to `false`
   - `script`: Locking script from output

### Usage

1. **Caching**: Coin is cached on first access
2. **Lookup**: Subsequent accesses are served from cache
3. **Spending**: When spent, coin is marked with `spent=true`
4. **Persistence**: Cache is flushed periodically to database

### Deletion

**Chain Reorganization**:
1. Coins are removed (disconnect from best chain)
2. Coins are restored from undo data (reconnect different chain)
3. `remove_coin()` discards coins from incorrect branch
4. `add_coin()` adds coins from correct branch

## Storage Format

### Serialization

**OutPoint** (36 bytes):
```
[0..32]   txid (Hash256)
[32..36]  index (u32 big-endian)
```

**Coin** (variable length):
```
[0..36]   outpoint
[36..44]  amount (u64 big-endian)
[44..52]  height (u64 big-endian)
[52]      coinbase flag (0x00 or 0x01)
[53]      spent flag (0x00 or 0x01)
[54..58]  script length (u32 big-endian)
[58..]    script bytes
```

## Thread Safety

- **CoinCache**: Uses `Arc<RwLock<>>` for concurrent readers, exclusive writers
- **CoinDatabase**: Thread-safe via underlying storage
- **UTXOSet**: Cloneable with shared cache/database refs
- **No global state**: Each chain manages its own UTXO set

## Performance Considerations

### Memory Usage
- Cache bounded by number of unspent coins
- Future LRU eviction will limit memory growth
- Snapshots are currently unbounded (future improvement)

### CPU Usage
- O(1) cache lookups via HashMap
- O(1) database lookups via storage indices
- No unnecessary cloning (use references where possible)

### I/O Usage
- Database access only on cache miss
- Batch writes via future WriteBatch implementation
- RocksDB will provide compression and caching

## Future Extension Points

### Phase 3C.2: RocksDB Backend
- Implement `UTXOStorage` for RocksDB
- Add full coin serialization to storage layer
- Implement atomic WriteBatch with commit/rollback
- Add recovery from corrupted state

### Phase 3E: Snapshots
- Implement consistent multi-coin snapshots
- Support UTXO snapshot at specific height
- Enable fast sync from snapshots

### Phase 3F: Pruning
- Remove old coins based on retention policy
- Archive spent coins to cold storage
- Implement pruning verification

### Phase 3G: AssumeUTXO
- Load pre-computed UTXO set at specific height
- Skip full UTXO scan during initial sync
- Reduce sync time significantly

### Future: Optimization Opportunities
- LRU cache eviction
- Bloom filters for non-existent coins
- Multi-level cache hierarchy
- UTXO set compression
- Merkle tree snapshots for verification

## Design Decisions

### Why Traits Over Concrete Types?

**Decision**: Use `CoinView` trait instead of concrete `UTXOSet` in ChainManager.

**Rationale**:
- Backend can be swapped without changing ChainManager
- Testing is simplified with mock implementations
- Future extensions (RocksDB, SQLite) don't require changes
- Follows Open/Closed Principle

### Why Layered Architecture?

**Decision**: Separate cache, database, and storage layers.

**Rationale**:
- Cache handles performance (frequently accessed coins)
- Database handles correctness (canonical storage)
- Storage handles backend choice (RocksDB, SQLite, etc.)
- Each layer can be optimized independently

### Why No Serde?

**Decision**: Use custom `Serializable` trait instead of `serde`.

**Rationale**:
- Ensures deterministic, canonical serialization
- Avoids JSON/YAML overhead
- Binary format is space-efficient
- Prevents accidental schema drift

## Security Considerations

1. **Script Validation**: NOT in UTXO engine (belongs in validator)
2. **Double Spend Prevention**: Enforced via spend flags and blockchain rules
3. **Replay Protection**: Handled by consensus layer
4. **Immutability**: Coins are immutable once created
5. **Race Conditions**: Prevented by RwLock and snapshot semantics

## Known Limitations

1. **Snapshots**: Currently returns empty (deferred to Phase 3E)
2. **WriteBatch**: Not yet atomic (deferred to Phase 3C.2)
3. **Full Coin Deserialization**: Limited by storage layer (Phase 3C.2 fix)
4. **No Pruning**: All coins retained indefinitely (Phase 3F)
5. **No Indexes**: Only lookup by outpoint (future optimization)

## Testing Coverage

- Coin creation, serialization, deserialization
- OutPoint ordering and comparison
- Coins collection operations
- Cache hit/miss patterns
- Database persistence
- Thread safety with concurrent operations
- Chain reorganization scenarios

## References

- **Transaction Types**: `crates/zeta-block/src/transaction.rs`
- **Block Types**: `crates/zeta-block/src/block.rs`
- **Storage Traits**: `crates/zeta-chain/src/storage.rs`
- **Chain Manager**: `crates/zeta-chain/src/chain_manager.rs`
