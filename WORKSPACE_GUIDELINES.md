# Workspace Guidelines

This document defines workspace standards for the Zeta Coin repository.

## Crate naming conventions

- Use `zeta-*` prefixes for workspace crates.
- Keep names short, descriptive, and focused on a single responsibility.
- Reserve `zeta-common`, `zeta-crypto`, and `zeta-core` for foundational crate boundaries.

## Module naming

- Use snake_case for Rust module names.
- Keep module scope narrow and aligned with crate responsibilities.
- Avoid deep module hierarchies unless necessary.

## Folder structure

- `crates/` contains workspace crates.
- `docs/` contains architecture, ADRs, and policy documentation.
- `examples/` contains usage examples for workspace crates.
- `tests/` contains integration and workspace-level tests.

## Documentation rules

- Every crate must include a README with purpose, responsibilities, dependencies, and limitations.
- Public Rust items should include documentation comments.
- Foundation crates should use `#![deny(missing_docs)]` when practical.

## Dependency policy

- Prefer workspace-managed dependencies.
- Remove unused dependencies from `Cargo.toml`.
- Avoid duplicate crate versions unless strictly required.
- Keep foundation crates minimal and isolated from higher-level application concerns.

## Review policy

- Use ADRs for architectural decisions affecting public APIs or dependencies.
- Record protocol and dependency decisions in `docs/adr/`.
- Treat foundational crates as stable surfaces for higher-level work.

## Testing policy

- Run `cargo test --workspace` regularly.
- Include unit tests for all public API behaviors.
- Add benchmark placeholders when performance-critical support is added.

## Benchmark policy

- Keep `benches/` directories or benchmark placeholders in each crate as needed.
- Benchmarks should not affect library behavior.

## Security policy

- Avoid unsafe code unless explicitly justified and reviewed.
- Protect secret material in cryptographic crates.
- Do not log private keys, secret seeds, or raw secret bytes.

## Versioning policy

- Use workspace versioning for consistency.
- Foundation crates may share the workspace version unless a specific release strategy requires otherwise.
- Use `version.workspace = true` in crate manifest files wherever possible.

## Public API policy

- Expose strongly typed domain primitives.
- Avoid leaking internal implementation details.
- Re-export foundation APIs deliberately, not automatically.
- Keep crate roots small and focused.
