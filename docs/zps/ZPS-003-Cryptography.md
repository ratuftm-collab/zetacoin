# ZPS-003: Cryptography and Hashing

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the cryptographic primitives and hashing algorithms used throughout the ZetaCoin protocol.

## Hash Functions

### BLAKE3

BLAKE3 is the canonical hashing algorithm for Zeta Coin and MUST be used for all consensus-critical hashing operations: block hashes, transaction hashes (txid), Merkle roots, and canonical signing preimages.

```
blake3(data: &[u8]) -> [u8; 32]
```

Notes:
- Any historical references to SHA-256 or double-SHA256 in older documents are legacy — the runtime implementation and protocol now standardize on BLAKE3.
- Implementations MUST NOT use SHA-256, RIPEMD-160, or other non-approved hashes for consensus-critical fields.

### Address payload hashing (BLAKE3)

Addresses are derived from BLAKE3(pubkey). The address payload is defined as the first 20 bytes of the BLAKE3 digest of the public key; the resulting payload is then encoded using Bech32m for human-readable addresses.

```
address_payload = first_20_bytes(BLAKE3(public_key))  // 20 bytes
address = Bech32m_encode(hrp, address_payload)
```

Note: historical specifications that referenced RIPEMD-160 or HASH160 are legacy. The canonical implementation uses BLAKE3 as described above.

## Digital Signatures

### Ed25519

Zeta Coin uses Ed25519 for all digital signatures. Message preimages for signatures MUST be hashed with BLAKE3 prior to signing (i.e., signature_preimage = BLAKE3(canonical_serialization)).

- **Scheme**: Ed25519
- **Signature Format**: 64-byte Ed25519 signature
- **Message Hashing**: BLAKE3 preimage

```
signature = ed25519_sign(message: &[u8], private_key) -> [u8; 64]
verify(message: &[u8], signature: &[u8; 64], public_key) -> bool
```

Historical note: older documents referenced ECDSA/secp256k1. That is legacy and retained only for historical context; implementations MUST use Ed25519 for signatures.

## Public Key Formats

### Compressed

33 bytes: prefix (1) + x-coordinate (32)
- 0x02 prefix: even y-coordinate
- 0x03 prefix: odd y-coordinate

### Uncompressed

65 bytes: 0x04 + x-coordinate (32) + y-coordinate (32)

## Address Generation

```
address_payload = first_20_bytes(BLAKE3(public_key))  // 20 bytes
address = Bech32m_encode(hrp, address_payload)
```

Addresses are encoded using Bech32m for human readability and error detection (not Base58Check). Historical references to RIPEMD-160 or HASH160 are legacy.

## Key Derivation

### BIP-32 Hierarchical Deterministic Wallets

Supports key derivation paths for wallet hierarchies.

```
child_key = derive(parent_key, path)
```

## Random Number Generation

Cryptographically secure random numbers are generated using:
- OS-provided sources (/dev/urandom on Unix, CryptGenRandom on Windows)
- For testing only: deterministic PRNG with seeded values

## See Also

- ZPS-002: Transaction Format
- ZPS-004: Consensus Mechanism
