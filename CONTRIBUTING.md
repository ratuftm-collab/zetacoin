# Contributing to ZetaCoin

Thank you for your interest in contributing to ZetaCoin! This document provides guidelines and instructions for contributing.

## Code of Conduct

This project and everyone participating in it is governed by our Code of Conduct. By participating, you are expected to uphold this code.

## How to Contribute

### Reporting Bugs

Before creating bug reports, please check the issue list as you might find out that you don't need to create one. When you are creating a bug report, please include as many details as possible:

* Use a clear and descriptive title
* Describe the exact steps which reproduce the problem
* Provide specific examples to demonstrate the steps
* Describe the behavior you observed after following the steps
* Explain which behavior you expected to see instead and why
* Include screenshots if possible

### Suggesting Enhancements

Enhancement suggestions are tracked as GitHub issues. When creating an enhancement suggestion, please include:

* Use a clear and descriptive title
* Provide a step-by-step description of the suggested enhancement
* Provide specific examples to demonstrate the steps
* Describe the current behavior and the expected behavior
* Explain why this enhancement would be useful

### Pull Requests

* Fill in the required template
* Follow the Rust code style (enforced by `cargo fmt`)
* Include appropriate test cases
* Update documentation as needed
* End all files with a newline

## Development Setup

```bash
# Clone the repository
git clone https://github.com/zetacoin/zetacoin.git
cd zetacoin

# Build the project
cargo build

# Run tests
cargo test --workspace

# Check formatting
cargo fmt --all -- --check

# Run linter
cargo clippy --workspace
```

## Commit Messages

* Use the present tense ("Add feature" not "Added feature")
* Use the imperative mood ("Move cursor to..." not "Moves cursor to...")
* Limit the first line to 72 characters or less
* Reference issues and pull requests liberally after the first line

## Code Style

We follow standard Rust conventions:

* Run `cargo fmt` before committing
* Run `cargo clippy` and address any warnings
* Write meaningful comments for complex logic
* Use meaningful variable and function names

## Testing

* Write tests for new features
* Ensure all tests pass: `cargo test --workspace`
* Aim for good code coverage
* Add integration tests for user-facing features

## Documentation

* Update `README.md` if there are changes in functionality
* Add doc comments to public items
* Update relevant ZPS or RFC documents
* Include examples where helpful

## License

By contributing to ZetaCoin, you agree that your contributions will be licensed under its MIT/Apache-2.0 dual license.
