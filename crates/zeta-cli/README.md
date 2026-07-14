# zeta-cli

Purpose

This crate is part of the Zeta Coin workspace and provides a focused set of responsibilities for the system.

Responsibilities

- Define `zeta-cli`-specific types and interfaces.
- Avoid blockchain validation, wallet, networking, or consensus logic unless explicitly required by its domain.
- Keep the crate's public API minimal and stable.

Dependencies

- `zeta-common = {'path': '../zeta-common'}`
- `zeta-rpc = {'path': '../zeta-rpc'}`
- `serde (workspace)`
- `serde_json (workspace)`
- `thiserror (workspace)`
- `tracing (workspace)`
- `tracing-subscriber (workspace)`
- `tokio (workspace)`
- `clap (workspace)`

Public API overview

This crate exposes its own strongly typed Rust interfaces for use by higher-level workspace crates.

Limitations

- This crate is not intended to implement a full application.
- It does not provide end-user workflows, networking, or storage abstractions beyond its own domain.

Future extension points

- Add domain-specific helpers and API surface area as the workspace matures.
- Keep public APIs backward compatible and document any changes in ADRs.
