# ZetaCoin

A Rust-based blockchain implementation with a focus on performance, security, and scalability.

## Overview

ZetaCoin is a modern blockchain platform designed to provide:
- **High Performance**: Optimized for transaction throughput and latency
- **Security First**: Cryptographic foundations and consensus mechanisms
- **Scalability**: Layer 2 solutions and sharding capabilities
- **Developer Friendly**: Comprehensive RPC APIs and SDK support

## Quick Start

### Prerequisites
- Rust 1.70+
- Cargo

### Building from Source

```bash
git clone https://github.com/zetacoin/zetacoin.git
cd zetacoin
cargo build --release
```

### Running a Node

```bash
cargo run --release --bin zeta-node
```

## Documentation

- **[Zeta Protocol Specifications (ZPS)](docs/zps/)** - Core protocol specifications
- **[RFCs](docs/rfc/)** - Enhancement proposals and discussions
- **[Architecture Diagrams](docs/diagrams/)** - System architecture visualization

## Project Structure

```
zetacoin/
├── crates/              # Rust crate modules
│   ├── zeta-common/    # Shared utilities
│   ├── zeta-crypto/    # Cryptographic primitives
│   ├── zeta-block/     # Block structures
│   ├── zeta-chain/     # Blockchain core
│   ├── zeta-storage/   # State storage
│   ├── zeta-network/   # P2P networking
│   ├── zeta-wallet/    # Wallet implementation
│   ├── zeta-miner/     # Mining engine
│   ├── zeta-rpc/       # JSON-RPC API
│   └── zeta-cli/       # Command-line interface
├── docs/                # Documentation
├── tests/               # Integration tests
├── scripts/             # Build and deployment scripts
└── examples/            # Usage examples
```

## Development

### Running Tests

```bash
cargo test --workspace
```

### Linting and Formatting

```bash
cargo fmt --all
cargo clippy --workspace
```

## Contributing

Please read [CONTRIBUTING.md](CONTRIBUTING.md) for details on our code of conduct and the process for submitting pull requests.

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the development roadmap and upcoming features.

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for release notes and version history.

## License

This project is dual-licensed under either of:

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

## Community

- **Discord**: [Join our Discord](https://discord.gg/zetacoin)
- **Twitter**: [@zetacoin](https://twitter.com/zetacoin)
- **Email**: contact@zetacoin.io
