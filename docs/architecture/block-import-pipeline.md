# Block Import Pipeline

The block import pipeline in ZetaCoin is responsible for accepting candidate blocks and processing them through isolated validation stages before they become part of the canonical chain.

## Responsibilities

- Receive block candidates from the chain manager.
- Execute sequential validation stages.
- Store accepted blocks in the block index.
- Update canonical chain state when the best chain changes.
- Emit internal blockchain events for each outcome.

## Stages

The pipeline is intentionally isolated into discrete stages:

1. Receive Block
2. Structural Validation
3. Header Validation
4. Transaction Validation
5. Consensus Validation
6. Store Block
7. Update ChainState
8. Emit Events

Each stage is implemented as part of the `DefaultChainManager` engine, while the actual validation rules are owned by `DefaultBlockValidator`. This keeps validation logic modular and replaceable.

## Design Decisions

- The pipeline is built around trait abstractions so the implementation can be replaced or extended without touching the engine topology.
- `BlockImportPipeline` is an external contract that composes with the chain manager, rather than a standalone monolithic function.
- Structural validation is separated from chain-context validation; this enforces a clean boundary between block integrity and chain continuity.
- The pipeline uses an internal event system so consumers can react to accepted, rejected, orphaned, fork-detected, and reorganized blocks without introducing networking concerns.

## Future Extension Points

- Add a dedicated consensus rules module for target adjustment and multi-algorithm proof-of-work.
- Introduce block metadata validation stages or transaction execution validation.
- Replace the in-memory event publisher with a durable event bus or observer pattern implementation.
