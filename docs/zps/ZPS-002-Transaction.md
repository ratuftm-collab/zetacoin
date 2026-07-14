# ZPS-002: Transaction Format and Validation

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the structure and validation rules for transactions in the ZetaCoin blockchain.

## Transaction Structure

```
Transaction {
    version: u32,                    // Transaction version
    inputs: Vec<TransactionInput>,   // Transaction inputs
    outputs: Vec<TransactionOutput>, // Transaction outputs
    lock_time: u32,                  // Block height or timestamp for lock
    nonce: u64,                      // Unique transaction identifier
    signature: Vec<u8>,              // Digital signature
}
```

## Transaction Input

```
TransactionInput {
    prev_tx_hash: [u8; 32],         // Hash of previous transaction
    prev_output_index: u32,          // Index of output being spent
    script: Vec<u8>,                 // Unlocking script
}
```

## Transaction Output

```
TransactionOutput {
    value: u64,                      // Amount in satoshis
    recipient: [u8; 32],             // Recipient public key hash
    script: Vec<u8>,                 // Locking script
}
```

## Transaction Validation Rules

1. **Format Validation**
   - Transaction must have at least one input (except coinbase)
   - Transaction must have at least one output
   - All inputs and outputs must be valid

2. **Signature Validation**
   - All inputs must have valid signatures
   - Signatures must be created with private key corresponding to prev output's recipient

3. **Value Validation**
   - Sum of input values must be >= sum of output values
   - No negative values
   - No value overflow

4. **Double Spend Prevention**
   - Each input must refer to an unspent output
   - No two inputs in the same transaction can spend the same output

5. **Coinbase Transactions**
   - Coinbase transactions have no inputs
   - Must be the first transaction in a block
   - Output value is controlled by protocol rules

## Fee Calculation

```
fee = sum(input_values) - sum(output_values)
```

Miners prefer transactions with higher fee rates (fee per byte).

## See Also

- ZPS-001: Block Structure
- ZPS-003: Cryptography
