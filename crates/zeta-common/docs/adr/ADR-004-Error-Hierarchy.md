# ADR-004: Error Hierarchy

## Status
Accepted

## Context
Multiple crates will need to interoperate and map errors to/from a common set
of concerns. A single flat error type is insufficient for future extension.

## Decision
Provide a `ZetaError` enum in `zeta-common` with higher-level variants such as:
- ValidationError
- SerializationError
- CryptoError
- StorageError
- NetworkError
- WalletError
- ConfigurationError
- InternalError

Each variant carries a human-readable message. This allows other crates to
implement From conversions while keeping the root type stable.

## Consequences
- Easier error mapping between crates.
- Centralized documentation of error categories.

## Future Considerations
- Consider introducing typed error structs or error codes if richer
  programmatic handling is required.
