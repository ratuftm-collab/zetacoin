# Dependency Graph

This document describes the current crate relationships and dependency direction for the Zeta Coin workspace.

## Crate relationships

- `zeta-common`
  - Provides shared primitive types, error handling, constants, and traits.
- `zeta-crypto`
  - Depends on `zeta-common`.
  - Provides cryptographic primitives and reusable crypto services.
- `zeta-core`
  - Depends on `zeta-common` and `zeta-crypto`.
  - Re-exports foundation APIs from both crates.
- `zeta-address`
  - Depends on `zeta-common` and `zeta-crypto`.
  - Provides address utilities built on common types and cryptographic primitives.
- `zeta-transaction`
  - Depends on `zeta-common` and `zeta-crypto`.
  - Provides transaction-related types and cryptographic helpers.
- `zeta-merkle`
  - Depends on `zeta-common` and `zeta-crypto`.
  - Implements Merkle tree abstractions used by higher-level crates.
- `zeta-block`
  - Depends on `zeta-common`, `zeta-transaction`, and `zeta-crypto`.
  - Defines block structures and proofs.
- `zeta-chain`
  - Depends on `zeta-common`, `zeta-block`, and `zeta-storage`.
  - Provides chain state and block processing abstractions.
- `zeta-storage`
  - Depends on `zeta-common`.
  - Provides storage interfaces and RocksDB integration.
- `zeta-consensus`
  - Depends on `zeta-common`, `zeta-block`, and `zeta-crypto`.
  - Holds consensus-related interfaces and configuration points.
- `zeta-network`
  - Depends on `zeta-common`, `zeta-block`, and `tokio`.
  - Provides networking abstractions for peer-to-peer messaging.
- `zeta-node`
  - Depends on `zeta-common`, `zeta-chain`, `zeta-network`, and `zeta-rpc`.
  - Coordinates subsystems for a running node.
- `zeta-rpc`
  - Depends on `zeta-common`, `zeta-chain`, and `tokio`.
  - Exposes RPC interfaces for node control and query.
- `zeta-cli`
  - Depends on `zeta-common`, `zeta-rpc`, and `clap`.
  - Provides command line tooling for interacting with the system.
- `zeta-wallet`
  - Depends on `zeta-common`, `zeta-crypto`, and `zeta-address`.
  - Provides wallet-related operations while avoiding blockchain or storage logic.

## Allowed dependencies

- `zeta-common` and `zeta-crypto` are foundation crates.
- Higher-level crates may depend on `zeta-common`, `zeta-crypto`, or `zeta-core`.
- Crate dependencies must flow in a single direction and avoid cycles.
- No downstream crate may be referenced by a lower-level foundational crate.

## Forbidden dependencies

- No crate may depend on a downstream crate that depends on it.
- No crate should depend on `zeta-node`, `zeta-rpc`, `zeta-cli`, or `zeta-wallet` from a lower-level foundational crate.
- Wallet, RPC, CLI, and Explorer crates should depend only on approved foundation APIs.

## Dependency direction

The approved dependency direction is:

```
zeta-common
  ↓
zeta-crypto
  ↓
zeta-core
  ↓
zeta-address
  ↓
zeta-transaction
  ↓
zeta-merkle
  ↓
zeta-block
  ↓
zeta-chain
  ↓
zeta-storage
  ↓
zeta-consensus
  ↓
zeta-network
  ↓
zeta-node
  ↓
zeta-rpc
  ↓
zeta-cli
  ↓
zeta-wallet
```

This graph is intended as a guideline for workspace growth. It does not imply that every crate must directly depend on the previous crate.
