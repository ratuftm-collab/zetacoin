# zeta-crypto Dependencies

This file documents the external crates used by zeta-crypto and the rationale
for their inclusion.

- ed25519-dalek (version 1.0.1)
  - Purpose: Ed25519 digital signature algorithm implementation used for key
    generation, signing and verification.
  - Why required: Ed25519 is an approved algorithm for Zeta Coin; ed25519-dalek
    is a well-maintained Rust implementation with modern APIs.
  - Possible replacement: libsodium-sys, or another audited Ed25519 implementation
    if project requirements change.

- blake3 (version 1.4)
  - Purpose: BLAKE3 hashing algorithm used for transaction/block IDs and address
    derivation.
  - Why required: BLAKE3 is the approved hash function. The crate provides a
    safe, fast implementation with a small API surface.
  - Possible replacement: A different Blake3 implementation or a native
    optimized binding if performance needs demand it.

- bech32 (version 0.8)
  - Purpose: Bech32m address encoding/decoding.
  - Why required: To provide human-readable address encoding with error
    detection according to the approved specification.
  - Possible replacement: A crate implementing bech32m or an in-house encoder
    if special address formats are required.

- rand (version 0.7)
  - Purpose: OS CSPRNG access (OsRng) for key generation and secure random bytes.
  - Why required: Secure random generation is required. The `ed25519-dalek` crate
    depends on `rand_core` traits corresponding to rand 0.7 in this configuration;
    to avoid multiple incompatible `rand_core` versions in the dependency graph
    we pin rand = "0.7" here.
  - Compatibility: If the workspace standardizes on a newer `rand`/`rand_core`
    version, update `ed25519-dalek` and other dependent crates together to keep
    a single `rand_core` version across the dependency graph.
  - Possible replacement: getrandom or rand_core directly if a smaller dependency
    surface is desired and dependency alignment is resolved.

- zeroize (version 1.5)
  - Purpose: Ensure secret material is zeroed on drop when possible.
  - Why required: Security hygiene — reduce secret material lifetime in memory.
  - Possible replacement: Implement manual zeroing (error-prone) or use a
    different zeroization crate.

Dev dependencies

- hex (version 0.4)
  - Purpose: Hex encoding/decoding used in tests and debug utilities.
  - Why required: Small utility for tests; not used in production-critical paths.
  - Possible replacement: custom hex implementation.
