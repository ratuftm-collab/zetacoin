# ZPS-001: Block Structure and Validation

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the structure of blocks in the ZetaCoin blockchain, including all required fields, validation rules, and serialization format.

## Block Header

The block header contains metadata about a block.

```
BlockHeader {
    version: u32,           // Protocol version
    prev_hash: [u8; 32],   // SHA-256 hash of previous block
    merkle_root: [u8; 32], // Merkle root of transactions
    timestamp: u64,        // Unix timestamp
    difficulty: u32,       // Proof-of-work difficulty
    nonce: u32,            // Proof-of-work solution
}
```

## Block Body

The block body contains the list of transactions.

```
BlockBody {
    transactions: Vec<Transaction>,
}
```

## Block Validation Rules

1. **Header Validation**
   - Block version must be supported
   - Timestamp must be within acceptable range (not in future, not too old)
   - Previous hash must match the previous block's hash
   - Merkle root must match the transaction tree

2. **Proof-of-Work Validation**
   - Block hash must satisfy difficulty requirement
   - Hash(header) < target (derived from difficulty)

3. **Transaction Validation**
   - All transactions must be valid
   - No duplicate transactions within block
   - Coinbase transaction must be first
   - Total transaction size must not exceed block size limit

4. **Chain Validation**
   - Block height must be previous height + 1
   - Block timestamp must be greater than previous block

## Serialization

Blocks are serialized in little-endian format for network transmission.

## See Also

- ZPS-002: Transaction Format
- ZPS-004: Consensus Mechanism
