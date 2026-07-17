# ZPS-004: Consensus Mechanism

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the consensus mechanism for ZetaCoin, using Proof-of-Work (PoW) to achieve distributed consensus.

## Proof-of-Work (PoW)

### Mining Process

Miners compete to solve a computational puzzle by finding a nonce value that produces a block hash below a target difficulty.

```
while nonce < u32::MAX {
    header.nonce = nonce
    block_hash = blake3(serialize(header))
    if block_hash < target {
        return block  // Valid block found
    }
    nonce += 1
}
```

### Difficulty Adjustment

The difficulty adjusts every 2016 blocks (approximately 2 weeks at 10-minute blocks).

```
new_target = old_target * (actual_time / expected_time)
new_difficulty = max_target / new_target
```

**Constraints**:
- Target cannot increase by more than 4x per adjustment
- Target cannot decrease by more than 1/4 per adjustment
- Minimum and maximum difficulty bounds apply

### Block Reward

- Miners receive a block reward for successfully mining a block
- Block reward follows a halving schedule
- Initial block reward: 50 ZTC
- Halving occurs every 210,000 blocks
- Total supply cap: 21 million ZTC

### Mining Reward Distribution

```
block_reward = initial_reward >> (blocks_mined / halving_interval)
transaction_fees = sum(transaction.fee)
miner_reward = block_reward + transaction_fees
```

## Chain Selection Rule

The longest chain (most accumulated work) is considered the valid chain.

```
// Longest valid chain wins
work_total_a = sum(difficulty_a)
work_total_b = sum(difficulty_b)

if work_total_a > work_total_b:
    chain_a is valid
else:
    chain_b is valid
```

## Orphan Blocks

Blocks that arrive out of order are temporarily stored as orphan blocks until their parent block arrives.

## Fork Resolution

### Temporary Forks

When two blocks at the same height are received, the node holds both until more blocks arrive.

### Permanent Forks

If the difficulty of one chain becomes greater than the other, the node switches to the chain with more work.

## See Also

- ZPS-001: Block Structure
- ZPS-005: P2P Network Protocol
