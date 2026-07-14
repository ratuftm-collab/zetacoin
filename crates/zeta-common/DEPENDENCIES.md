# Dependency Policy for zeta-common

This document records the dependency policy for the `zeta-common` crate.

Guidelines

- Only include external crates when strictly necessary.
- Prefer implementing small utilities in-house to avoid transitive dependency bloat.
- When adding an external dependency, document:
  - crate name
  - purpose
  - why it is required
  - possible future replacement

Current dependencies

- None. The crate intentionally avoids external dependencies to remain a
  lightweight foundational library. Higher-level crates in the workspace are
  expected to opt into serialization, cryptography, networking, or storage
  dependencies as required.

Adding a dependency

When a dependency is added to `zeta-common`, update this file with an entry
containing the following details:

- crate: <name>
- purpose: <what it is used for>
- why required: <rationale>
- replacement: <alternatives or possible future replacement>

Example entry (if serde were added):

- crate: serde
- purpose: optional Serialize/Deserialize impls for primitives
- why required: to provide canonical serialization across the workspace
- replacement: a custom lightweight serializer or `rkyv` for zero-copy in
  performance-critical paths


Rationale

Keeping `zeta-common` dependency-free reduces coupling and allows different
workspace crates to select the serialization, crypto, and storage libraries
that best fit their needs.
