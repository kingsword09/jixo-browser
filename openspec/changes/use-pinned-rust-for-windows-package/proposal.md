# Proposal

## Why

The Windows packaging script invokes `cargo` by name after loading the Visual Studio build environment. On the connected Windows host, a standalone Rust 1.93 installation appeared before rustup in `PATH`, so packaging used that compiler and failed because NSH 0.10.1 requires Rust 1.97 or later. The repository's pinned nightly was installed and usable through rustup.

## What Changes

- Read the Rust toolchain channel from `rust-toolchain.toml` in the Windows packaging script.
- Run both the locked release build and Cargo metadata query through `rustup run` with that channel.
- Specify Windows packaging behavior that remains on the repository-pinned Rust toolchain when another Rust installation precedes rustup in `PATH`.

## Capabilities

### New Capabilities

- `desktop-build-packaging`: Windows package builds use the repository-pinned Rust toolchain and locked dependencies.

## Impact

- `scripts/package-windows.ps1` changes Cargo invocation only. The CEF archive, ABI checks, build profile, output layout, and acceptance behavior remain the same.
- OpenSpec gains a Windows packaging requirement and deterministic validation through the live package script.
