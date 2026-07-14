# ZPS-003: Cryptography and Hashing

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the cryptographic primitives and hashing algorithms used throughout the ZetaCoin protocol.

## Hash Functions

### SHA-256

Used for general hashing (block hashes, transaction hashes, merkle trees).

```
hash256(data: &[u8]) -> [u8; 32]
```

Double SHA-256 is used for certain critical hashes:

```
hash256_double(data: &[u8]) -> [u8; 32] {
    hash256(hash256(data))
}
```

### RIPEMD-160

Used for address generation from public keys.

```
ripemd160(data: &[u8]) -> [u8; 20]
```

## Digital Signatures

### ECDSA (secp256k1)

All transaction signatures use ECDSA with the secp256k1 curve.

- **Curve**: secp256k1
- **Signature Format**: (r, s) as 32-byte values
- **Message Hashing**: SHA-256

```
signature = sign(message_hash: [u8; 32], private_key: [u8; 32]) -> (r, s)
verify(message_hash: [u8; 32], signature: (r, s), public_key: &[u8]) -> bool
```

## Public Key Formats

### Compressed

33 bytes: prefix (1) + x-coordinate (32)
- 0x02 prefix: even y-coordinate
- 0x03 prefix: odd y-coordinate

### Uncompressed

65 bytes: 0x04 + x-coordinate (32) + y-coordinate (32)

## Address Generation

```
address = ripemd160(sha256(public_key))  // 20 bytes
```

Addresses are typically encoded in Base58Check format for human readability.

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
