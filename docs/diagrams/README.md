# ZetaCoin Architecture Diagrams

This directory contains architecture diagrams for the ZetaCoin blockchain.

## Diagrams Available

### System Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    ZetaCoin Full Node                        │
├─────────────────────────────────────────────────────────────┤
│                                                               │
│  ┌────────────────────────────────────────────────────────┐  │
│  │              Network Layer (libp2p)                     │  │
│  │  - Peer discovery                                       │  │
│  │  - Block/Transaction propagation                        │  │
│  │  - Sync coordination                                    │  │
│  └────────────────────────────────────────────────────────┘  │
│                           ▲                                   │
│                           │                                   │
│  ┌────────────────────────┴────────────────────────────────┐  │
│  │              Consensus Layer                            │  │
│  │  - Block validation                                     │  │
│  │  - Transaction validation                               │  │
│  │  - Chain reorganization                                 │  │
│  └────────────────────────────────────────────────────────┘  │
│                           ▲                                   │
│                           │                                   │
│  ┌────────────────────────┴────────────────────────────────┐  │
│  │              State Layer                                │  │
│  │  - UTXO set management                                  │  │
│  │  - Account state                                        │  │
│  │  - Block state storage                                  │  │
│  └────────────────────────────────────────────────────────┘  │
│                           ▲                                   │
│                           │                                   │
│  ┌────────────────────────┴────────────────────────────────┐  │
│  │              Storage Layer (RocksDB)                    │  │
│  │  - Block database                                       │  │
│  │  - State database                                       │  │
│  │  - Transaction index                                    │  │
│  └────────────────────────────────────────────────────────┘  │
│                                                               │
└─────────────────────────────────────────────────────────────┘
```

### Module Dependencies

```
zeta-cli
  └── zeta-rpc
      └── zeta-chain
          ├── zeta-block
          ├── zeta-network
          └── zeta-storage
              └── zeta-common

zeta-wallet
  └── zeta-crypto
      └── zeta-common

zeta-miner
  ├── zeta-chain
  └── zeta-crypto
```

## Adding New Diagrams

To add a new diagram:

1. Create a new markdown file: `DIAGRAM-NAME.md`
2. Use ASCII art or embed SVG/PNG images
3. Include a brief description of the diagram

## Tools

Diagrams can be created using:
- ASCII art (for simple diagrams)
- PlantUML for sequence and component diagrams
- Mermaid for flowcharts and state diagrams
- Draw.io for complex architectural diagrams
