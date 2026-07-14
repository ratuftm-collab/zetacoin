# ADR-009: Address Derivation Scheme

## Status
Accepted

## Context
Addresses must be human-readable, compact, and error-detecting. The approved
algorithms include BLAKE3 for hashing and Bech32m for human-readable addressing.
Zeta Coin requires a clear, documented derivation from public keys to address
payloads to ensure interoperability across clients and wallets.

## Decision
Derive addresses as follows:

1. Compute BLAKE3(pubkey) over the raw 32-byte Ed25519 public key.
2. Take the first 20 bytes of the digest as the address payload.
3. Encode the payload using Bech32m with the chosen HRP (e.g., "zt").

Rationale:
- BLAKE3 is fast, secure, and approved for Zeta Coin hashing needs.
- Truncating to 20 bytes provides shorter addresses (40 hex characters) while
  retaining adequate collision resistance for the foreseeable future.
- Bech32m provides strong error detection and a user-friendly format.

## Consequences
- Addresses are concise and easy to type with Bech32m checks.
- Truncation to 20 bytes reduces protection compared to full 32-byte digest,
  but collision probability remains extremely low (160-bit security).

## Security Implications
- Collision resistance: Using the first 20 bytes means 160-bit collision
  resistance; this is sufficient for address uniqueness under normal threat
  models.
- Preimage resistance: BLAKE3 maintains preimage resistance properties for the
  full 256-bit digest; truncation does not materially affect preimage attacks
  in realistic scenarios.
- If future attack models demand stronger guarantees, the payload length can be
  increased and a new address version introduced (see Future Considerations).

## Future Considerations
- Versioning: Introduce a version byte or script type to the payload to allow
  multiple address formats coexisting (requires ADR update).
- Migration: If payload length or derivation changes, provide a migration plan
  allowing wallets to detect and support both formats for a transition period.

