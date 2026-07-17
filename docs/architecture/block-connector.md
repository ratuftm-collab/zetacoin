# Block Connector Architecture

This document describes the Phase 3D.2.1 block connector foundation for ZetaCoin.

## Responsibilities

- Define the public API surface for future block connection.
- Expose dependency injection points for backend-agnostic state transition.
- Provide a skeleton implementation with stubs for later phases.
- Preserve the existing clean architecture and avoid business logic in this phase.

## Dependencies

The block connector depends only on abstract traits:

- `CoinView` for UTXO access and mutation.
- `ChainStateStorage` for persistent chain state updates.
- `UndoStorage` for storing undo records.
- `MetadataStorage` for block metadata and chain best-tip updates.
- `EventPublisher` for emitting chain events.
- `WriteBatch` for atomic batch commits and rollbacks.

These dependencies are injected through `BlockConnectorBuilder`.

## Extension Points

The connector is designed with future expansion in mind:

- `connect_block` will execute block state transition logic.
- `disconnect_block` will reverse block application for reorganizations.
- `prepare_context` will assemble the runtime context for a connect/disconnect.
- `commit` and `rollback` will manage transactional state changes.

## Future Phases

Future work will implement the actual block connection engine:

- Input coin loading and spending.
- Output creation.
- Undo record generation.
- Coin cache flushing.
- Write batch commit and rollback semantics.
- Chain state and metadata updates.
- Event emission for `BlockConnected` and related events.
