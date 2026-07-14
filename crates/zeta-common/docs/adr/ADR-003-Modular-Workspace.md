# ADR-003: Modular Workspace

## Status
Accepted

## Context
The project is structured as a workspace with multiple crates (node, wallet,
consensus, storage, etc.). Clear boundaries between domain primitives and
higher-level behavior reduce coupling.

## Decision
Keep `zeta-common` free of blockchain logic, networking, cryptography, and
wallet behavior. Higher-level crates own those responsibilities and may depend
on `zeta-common` for shared types.

## Consequences
- Fewer cross-cutting dependencies.
- `zeta-common` remains small and stable.

## Future Considerations
- If cross-cutting utilities are needed (e.g., canonical serialization), add
  them carefully behind feature flags.
