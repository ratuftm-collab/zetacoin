# Architecture Freeze

This document records the current architecture freeze for the Zeta Coin foundation crates.

## Frozen crates

- `zeta-common`
- `zeta-crypto`

## Freeze policy

These foundation crates are considered architecture frozen.

### Meaning

- Only bug fixes may be introduced.
- API changes require an approved ADR.
- New dependencies require a formal review.
- No blockchain or consensus logic may be added to these crates.
- Future crates must adapt to the foundation without changing its core public APIs.

### Rationale

Freezing the foundation crates preserves stability and enables higher-level development to proceed with confidence.

### Review process

Any proposed change to frozen crates must be documented with an ADR and reviewed by the architecture team.
