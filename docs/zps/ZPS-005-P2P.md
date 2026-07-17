# ZPS-005: Peer-to-Peer Network Protocol

**Status**: Draft
**Author**: ZetaCoin Contributors
**Created**: 2024-07-12

## Overview

This specification defines the P2P network protocol used by ZetaCoin nodes to communicate and synchronize the blockchain.

## Connection Protocol

### Handshake

When two nodes connect, they perform a handshake to exchange version information.

```
1. Node A sends Version message
   - version: u32
   - timestamp: u64
   - user_agent: String
   - network: u32
   - node_id: [u8; 32]

2. Node B responds with Version message
3. Both nodes send VerAck message
4. Connection is established
```

## Message Types

### Control Messages

- **Version**: Exchange node information
- **VerAck**: Acknowledge version message
- **Ping**: Check connection and measure latency
- **Pong**: Response to Ping
- **Addr**: Exchange peer addresses
- **GetAddr**: Request peer addresses

### Data Messages

- **Inv**: Announce available data (blocks, transactions)
- **GetData**: Request specific blocks or transactions
- **Block**: Transmit a complete block
- **Tx**: Transmit a transaction
- **GetBlocks**: Request blocks by hash
- **GetHeaders**: Request block headers

## Message Format

```
Message {
    magic: u32,              // Network magic bytes
    command: [u8; 12],       // Message type
    length: u32,             // Payload length
    checksum: [u8; 4],       // First 4 bytes of BLAKE3(payload) as checksum
    payload: Vec<u8>,        // Message data
}
```

## Data Propagation

### Block Propagation

```
1. Miner creates block
2. Miner broadcasts Block message to peers
3. Peers validate block
4. Valid peers re-broadcast to their peers
5. Block propagates across network
```

### Transaction Propagation

```
1. Transaction originator creates transaction
2. Broadcasts Tx message (or announces with Inv)
3. Peers validate transaction
4. Valid peers relay to mempool
5. Miners include in blocks
```

## Peer Discovery

Nodes discover new peers through:

1. **DNS Seeds**: Hard-coded seed nodes
2. **Addr Messages**: Peer addresses shared by other nodes
3. **Direct Connection**: Manual peer addition

## Network Timeout

- Default peer connection timeout: 5 seconds
- Idle peer timeout: 30 minutes (if no activity)
- Block request timeout: 60 seconds

## See Also

- ZPS-004: Consensus Mechanism
- ZPS-001: Block Structure
