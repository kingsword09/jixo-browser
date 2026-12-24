## ADDED Requirements

### Requirement: Use the repository-pinned Rust toolchain for Windows packaging

The Windows package script SHALL invoke every Cargo command through the Rust toolchain declared in `rust-toolchain.toml`, set `RUSTC` to that toolchain's compiler, and keep dependency resolution locked.

#### Scenario: A different Rust installation precedes rustup in PATH

- **WHEN** the Visual Studio build environment exposes a Rust compiler older than the dependencies require
- **THEN** Windows packaging SHALL use the repository-pinned toolchain through rustup and complete the locked build and metadata query
