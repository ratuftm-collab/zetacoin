# Transaction Repository

This document describes the Transaction Repository foundation for ZetaCoin.

## Motivation

Blocks in ZetaCoin only store `TransactionId` references. This design keeps block
headers and merkle proofs compact while letting full transaction contents live
separately in a dedicated repository.

## Why transactions live separately

- Blocks remain small and cache-friendly.
- Full transaction data can be loaded on demand by the block connector.
- Transaction storage can be pruned or checkpointed independently.
- Future features such as transaction indexing, fast lookup, and historical
  archive modes become easier to implement.

## Architecture

The transaction repository is intentionally backend-agnostic and trait-based.
The key abstractions are:

- `TransactionStorage`: low-level persistence operations.
- `TransactionRepository`: high-level bulk operations and flush semantics.
- `TransactionBatch`: atomic batch writes for future persistent backends.

The repository is injectable into the block connector via dependency
injection, preserving Clean Architecture and separating storage concerns from
block connection logic.

## Benefits

- Memory usage is optimized by avoiding duplication of transaction bodies in
  block metadata and block index structures.
- Pruning can be implemented as a storage-level policy without changing block
  model semantics.
- Snapshots and batch writes can be supported by backends independently of the
  core engine.
- Fast indexing of transactions is possible without forcing every consumer to
  parse full blocks.

## Future extension points

- RocksDB-backed `TransactionStorage` and `TransactionRepository`.
- Transaction pruning / archive modes.
- Snapshot-based read views for consistent multi-threaded access.
- Full transaction index support for wallets, RPC, and mempool integration.
- AssumeUTXO-style state roots and checkpoint validation.
