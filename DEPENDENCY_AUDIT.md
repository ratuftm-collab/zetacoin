# Phase 3A Dependency Audit

This audit inspects the newly added `crates/zeta-chain` modules for dependency correctness, trait abstraction, and cycle safety.

Modules audited:
- `chain_manager.rs`
- `validator.rs`
- `fork.rs`
- `index.rs`
- `orphan.rs`
- `events.rs`

## Summary

No cyclic dependencies were introduced among the reviewed modules.

Verified facts:
- `Validator` is completely independent from storage.
- `ForkManager` is completely independent from storage.
- `EventSystem` has no dependency on networking.
- `ChainManager` depends only on abstraction traits for engine collaborators.
- `BlockIndex` contains no consensus logic.
- `OrphanPool` contains no validation logic.

## Module dependency details

### chain_manager.rs

Incoming dependencies:
- Imported by `crates/zeta-chain/src/lib.rs` and unit tests.
- Uses concrete data types from `crate::Block`, `crate::ChainState`, and `crate::events::BlockEvent`.

Outgoing dependencies:
- `crate::validator::BlockValidator` (trait object)
- `crate::index::BlockIndex` (trait object)
- `crate::orphan::OrphanPool` (trait object)
- `crate::fork::ForkManager` (trait object)
- `crate::events::EventPublisher` (trait object)
- `crate::chainstate::ChainStateStorage` (trait object)
- `crate::chainstate::ChainState` (concrete data)

Trait dependencies:
- `BlockValidator`
- `BlockIndex`
- `OrphanPool`
- `ForkManager`
- `EventPublisher`
- `ChainStateStorage`

Concrete implementation dependencies:
- In production code: none beyond the required concrete `ChainState` type and `Arc<Block>` ownership.
- In tests: `MemoryEventPublisher`, `DefaultForkManager`, `MemoryBlockIndex`, `MemoryOrphanPool`, `DefaultBlockValidator`.

Notes:
- `ChainManager` correctly uses trait objects for collaborators.
- The `ChainManager` implementation does not rely on concrete storage implementations.
- `current_state()` returns a cloned `ChainState`; this is data ownership rather than a dependency.

### validator.rs

Incoming dependencies:
- Used by `chain_manager.rs` and unit tests.

Outgoing dependencies:
- `crate::Block`
- `zeta_common::traits::{Hashable, Validate}`
- `zeta_common::hash::Hash256`
- `zeta_common::timestamp::Timestamp`
- `zeta_common::result::Result`
- `zeta_common::ZetaError`
- `zeta_merkle::merkle_root`

Trait dependencies:
- `Hashable`
- `Validate`

Concrete implementation dependencies:
- `DefaultBlockValidator` is a concrete validator that implements the trait.

Notes:
- There is no import of storage-related modules or traits.
- The validator is storage-independent and also networking-independent.
- Validation logic is appropriately isolated from persistence.

### fork.rs

Incoming dependencies:
- Used by `chain_manager.rs` and unit tests.

Outgoing dependencies:
- `crate::Block`
- `crate::index::BlockIndex` (trait)
- `zeta_common::result::Result`
- `zeta_common::ZetaError`

Trait dependencies:
- `BlockIndex`

Concrete implementation dependencies:
- `DefaultForkManager`

Notes:
- There is no storage or networking dependency.
- `ForkManager` depends only on block and index abstractions.

### index.rs

Incoming dependencies:
- Used by `chain_manager.rs`, `fork.rs`, and unit tests.

Outgoing dependencies:
- `crate::Block`
- `zeta_common::hash::Hash256`
- `zeta_common::height::BlockHeight`
- `zeta_common::result::Result`
- `zeta_common::ZetaError`
- `std::collections::HashMap`
- `std::sync::{Arc, RwLock}`

Trait dependencies:
- `BlockIndex`

Concrete implementation dependencies:
- `MemoryBlockIndex`

Notes:
- `BlockIndex` contains no consensus logic. It only implements indexing and lookup semantics.
- `total_work` storage is kept as metadata; no chain selection or fork logic occurs here.
- `MemoryBlockIndex` is a concrete in-memory prototype.

### orphan.rs

Incoming dependencies:
- Used by `chain_manager.rs` and unit tests.

Outgoing dependencies:
- `crate::Block`
- `zeta_common::hash::Hash256`
- `zeta_common::result::Result`
- `zeta_common::ZetaError`
- `std::collections::HashMap`
- `std::sync::{Arc, RwLock}`

Trait dependencies:
- `OrphanPool`

Concrete implementation dependencies:
- `MemoryOrphanPool`

Notes:
- `OrphanPool` contains no validation or consensus logic.
- It solely stores orphans and reconnects child blocks when parent blocks appear.

### events.rs

Incoming dependencies:
- Used by `chain_manager.rs` and unit tests.

Outgoing dependencies:
- `zeta_common::hash::Hash256`
- `zeta_common::height::BlockHeight`
- `zeta_common::timestamp::Timestamp`
- `zeta_common::result::Result`
- `zeta_common::ZetaError`
- `std::sync::{Arc, RwLock}`
- `std::fmt`

Trait dependencies:
- `EventPublisher`

Concrete implementation dependencies:
- `MemoryEventPublisher`

Notes:
- `EventSystem` has no networking dependency. It only depends on shared block event domain types.
- The publisher trait is a clean abstraction for future event sinks.

## Dependency graph

```
chain_manager.rs
  -> BlockValidator (trait)
  -> BlockIndex (trait)
  -> OrphanPool (trait)
  -> ForkManager (trait)
  -> EventPublisher (trait)
  -> ChainStateStorage (trait)
  -> ChainState (data)

validator.rs
  -> Block (data)
  -> zeta_common
  -> zeta_merkle

fork.rs
  -> Block (data)
  -> BlockIndex (trait)
  -> zeta_common

index.rs
  -> Block (data)
  -> zeta_common
  -> std::sync / std::collections

orphan.rs
  -> Block (data)
  -> zeta_common
  -> std::sync / std::collections

events.rs
  -> zeta_common
  -> std::sync / std::fmt
```

No cycles exist in the reviewed module graph.

## Verification checklist

- Validator independent from Storage: confirmed. `validator.rs` imports no storage modules or traits.
- ForkManager independent from Storage: confirmed. `fork.rs` imports only `BlockIndex`, `Block`, and common utilities.
- EventSystem networking-free: confirmed. `events.rs` imports no networking modules or traits.
- ChainManager depends only on abstractions: confirmed. It uses trait objects for all engine extension points.
- BlockIndex contains no consensus logic: confirmed. Its only responsibilities are index insertion and lookup.
- OrphanPool contains no validation logic: confirmed. It stores and retrieves orphan blocks only.

## Recommendations

### Dependency inversion
- The current architecture already uses dependency inversion in the chain manager for all major collaborators.
- Consider applying the same inversion to `ChainState` persistence: a separate `ChainStateProvider` trait could further decouple chain state querying from `ChainStateStorage` mutation.
- `EventPublisher` is a good abstraction, but the event interface may eventually benefit from a separate `EventSubscriber` or observer trait rather than exposing polling via `events()`.

### Traits replacing structs
- No immediate structural replacement is necessary in the reviewed engine: `MemoryBlockIndex`, `MemoryOrphanPool`, and `MemoryEventPublisher` are concrete prototype implementations behind traits.
- If the storage layer becomes pluggable across crates, consider moving the trait definitions to a higher-level crate and keeping implementations internal to the chain crate.

### Arc<RwLock> removal
- `MemoryBlockIndex`, `MemoryOrphanPool`, and `MemoryEventPublisher` each use `Arc<RwLock<...>>`.
- These are acceptable for a thread-safe prototype, but if the chain engine is not concurrently accessed at this layer, the locking wrappers can be removed to reduce runtime overhead.
- `Arc<RwLock>` is most likely unnecessary in the in-memory event publisher if event storage is only used in tests.

### Unnecessary clones
- `ChainManager::current_state()` clones `ChainState` on each call.
- `events.rs::events()` clones the entire event vector.
- `index.rs` query methods allocate new `Vec<Arc<Block>>` results on each call.
- `MemoryOrphanPool::take_children()` and `MemoryBlockIndex::get_by_height()` / `get_by_previous_hash()` clone `Arc<Block>` handles to return owned results.
- These clones are not incorrect, but they should be reviewed for performance once the engine moves from prototype to production.

## Conclusion
The dependency structure in the new Phase 3A components is sound. No cyclic dependencies were detected. The subsystem boundaries are mostly correct and trait-based. The key areas for future refinement are lightweight ownership, event subscription abstractions, and optional reduction of `Arc<RwLock>` usage in in-memory prototypes.
