Storage Layer — ZetaCoin (Phase 3C.1)

Overview
--------
This document describes the Storage Abstraction Layer introduced in Phase 3C.1.
The goal is to decouple higher-level chain logic (ChainManager, Validator,
ForkManager, Pipeline, EventSystem) from any concrete storage backend. The
storage layer provides trait-based abstractions that allow pluggable backends
(e.g., in-memory, RocksDB, SQLite) without changing the rest of the codebase.

Design
------
- All storage surfaces are represented as traits and expose thread-safe
  (Send + Sync) APIs returning zeta_common::Result.
- A memory-backed implementation is provided for testing and development. It
  uses Arc<RwLock<...>> internally to ensure thread-safety.
- A minimal WriteBatch/atomic abstraction is provided so persistent backends
  can implement batched writes (begin/commit/rollback) later without changing
  higher-level code.

Provided traits
---------------
- BlockStorage
  - save_block(block)
  - load_block(hash) -> Option<Block>
  - delete_block(hash)
  - has_block(hash)
  - get_block_by_hash(hash)
  - get_block_by_height(height)
  - begin_batch() -> WriteBatch

- HeaderStorage
  - save_header(header)
  - load_header(hash)
  - get_tip()
  - get_header_by_height(height)
  - begin_batch()

- BlockIndexStorage
  - save_index(block, total_work)
  - load_index(hash)
  - children(hash)
  - parent(block)

- ChainStateStorage (existing)
  - load(), save(state), rollback(height)

- UTXOStorage
  - save_coin(coin), spend_coin(txid, index), restore_coin(coin), get_coin, contains

- UndoStorage
  - save_undo(block_hash, undo), load_undo(block_hash), delete_undo(block_hash)

- MetadataStorage
  - save_best_hash, save_best_height, save_chain_work, load_metadata

Memory backends
---------------
For each trait above a corresponding Memory* implementation is provided
(e.g., MemoryBlockStorage, MemoryHeaderStorage, MemoryUTXOStorage, etc.).
They are implemented with Arc<RwLock<...>> and are thread-safe, non-panicking,
and intended for unit tests and in-memory runs.

WriteBatch
----------
A minimal WriteBatch trait was introduced with `commit()` and `rollback()`.
MemoryWriteBatch is a no-op implementation that always succeeds. This
establishes the API surface for persistent backends to offer true atomic
batched writes in Phase 3C.2 / Phase 3D without API changes.

Integration with ChainManager
-----------------------------
ChainManager already depends on trait abstractions (BlockIndex, ChainStateStorage,
OrphanPool, ForkManager). The new storage traits are additive and backend-agnostic.
Where appropriate the existing in-memory index (MemoryBlockIndex) implements
BlockIndexStorage and can be used as an index backend.

Extension points / future work
------------------------------
- Implement RocksDB-backed versions of each trait (BlockStorage, HeaderStorage,
  BlockIndexStorage, UTXOStorage, UndoStorage, MetadataStorage) and ensure the
  same traits are used by the chain engine.
- Implement a transactional WriteBatch against RocksDB or other persistent
  store for atomic commit/rollback semantics.
- Add snapshot and pruning interfaces that leverage the existing Metadata
  and Undo storages.

Security and correctness considerations
--------------------------------------
- Memory backends are for testing and development only — persistent backends
  must ensure crash-safety and atomicity for chain state updates.
- Concurrency is guarded via RwLock; persistent backends should use native
  concurrency primitives or database transactions where appropriate.

Files
-----
- crates/zeta-chain/src/storage.rs — trait definitions and Memory* implementations
- crates/zeta-chain/src/lib.rs — storage traits re-exported

Status
------
Phase 3C.1 storage trait layer implemented and unit tests executed. The
workspace builds cleanly and passes clippy and tests.
