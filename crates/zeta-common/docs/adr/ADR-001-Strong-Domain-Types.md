# ADR-001: Strong Domain Types

## Status
Accepted

## Context
A large codebase with multiple crates needs a stable foundation of strongly-typed
primitives (Amount, Hash256, Address, Timestamp, BlockHeight, ProtocolVersion)
so that domain mistakes are caught at compile time and accidental mixing of
primitive numeric types is avoided.

## Decision
Create `zeta-common` to house newtype wrappers for domain primitives. Expose
these types with documentation and conversion helpers.

## Consequences
- Safer APIs across the workspace.
- Slight verbosity due to wrappers, but improved correctness.
- Central place to evolve representation without breaking consumers.

## Future Considerations
- Add optional serde impls behind a feature flag if needed.
- Consider `non-zero` wrappers for invariants where appropriate.
