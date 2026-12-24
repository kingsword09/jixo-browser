# Design

## Context

The Windows packager loads the Visual Studio x64 environment before invoking Cargo. That environment can put a standalone Rust installation ahead of rustup's proxy in `PATH`. Cargo then reports a compiler version unrelated to the repository's `rust-toolchain.toml` and rejects dependencies whose minimum Rust version exceeds that installation.

## Decisions

### 1. Use the repository toolchain declaration

Read the `channel` value from `rust-toolchain.toml` rather than duplicating the nightly version in the packaging script. Resolve `rustup.exe` after Visual Studio environment setup, then call `rustup run <channel> cargo` for both `cargo build --locked` and `cargo metadata --locked`.

Set `RUSTC` to the compiler path returned by `rustup which rustc --toolchain <channel>`. Cargo may inherit a PATH where a standalone stable `rustc.exe` appears before rustup's proxy, even when Cargo itself is launched through `rustup run`.

This keeps the package script aligned with future toolchain updates and gives both Cargo commands the same compiler independent of PATH ordering.

### 2. Keep build inputs locked

The package build and metadata query continue to use `--locked`. No dependency, target, CEF version, linker setting, or release profile changes.

## Validation

Run the Windows package script on a host where a Rust installation older than the project dependencies precedes rustup in `PATH`. The script must complete using the toolchain declared by the repository and produce the existing package layout.
