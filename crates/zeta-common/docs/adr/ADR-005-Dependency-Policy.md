# ADR-005: Dependency Policy

## Status
Accepted

## Context
Foundational crates should avoid unnecessary external dependencies to reduce
transitive bloat and provide flexibility for higher-level crates to choose
libraries that best fit their needs.

## Decision
Keep `zeta-common` dependency-free by default. If a dependency is required,
record it in `DEPENDENCIES.md` including purpose and replacement options.

## Consequences
- Small, stable foundation crate.
- Extra effort when adding widely-used utilities (serialization, crypto).

## Future Considerations
- Add optional features for common tooling (e.g., `serde`) guarded behind
  feature flags when demand justifies it.
