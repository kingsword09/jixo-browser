# Proposal

## Why

The repository currently gates the macOS CEF host, helper binary, shared CEF engine adapter, build script, packaging script, and measurement scripts to `x86_64-apple-darwin` (Intel macOS). On Apple Silicon (`aarch64-apple-darwin`), developers cannot build, package, or run the native macOS CEF host or acceptance suites, which blocks both native arm64 desktop parity and the upcoming Phase 2 NSH macOS shell integration on Apple Silicon machines.

## What Changes

- Enable `aarch64-apple-darwin` alongside `x86_64-apple-darwin` across `Cargo.toml`, `build.rs`, `src/main.rs`, `src/bin/helper.rs`, and `src/engine.rs` while preserving Intel macOS and Windows x64 compilation.
- Fix macOS monotonic timestamp conversion in `src/mac/shell/windows.rs`, `scripts/measure-macos.py`, and `scripts/reference-fullscreen-macos.swift` to scale `mach_absolute_time()` / `proc_pid_rusage()` ticks via `mach_timebase_info` so arm64 (non-1:1 timebase) reports accurate nanoseconds.
- Update `scripts/package-macos.sh` to detect the host architecture (`x86_64` or `arm64`), select the matching Rust target (`x86_64-apple-darwin` or `aarch64-apple-darwin`), and pin the official CEF `156.0.35+gee5e2fa+chromium-156.0.8078.149` archive with distinct per-architecture SHA-256 checksums (`macosx64_client` and `macosarm64_client`).
- Update macOS acceptance and measurement scripts (`scripts/smoke-macos.py`, `scripts/test-bundle-macos.py`, `scripts/test-manager-macos.py`, `scripts/test-windows-macos.py`, `scripts/test-drag-macos.py`, `scripts/measure-macos.py`, `scripts/measure-windows-macos.py`, `scripts/measure-motion-macos.py`, `scripts/measure-fullscreen-macos.py`) to accept both `x86_64` and `arm64` on Darwin and report the actual runtime architecture instead of hardcoding `x64`.

## Capabilities

### New Capabilities

### Modified Capabilities
- `macos-cef-host`: Extend the macOS CEF host, packaging script, and acceptance/measurement harnesses to support Apple Silicon (`arm64` / `aarch64-apple-darwin`) in addition to Intel macOS (`x86_64`), with separate checksum-pinned official CEF archives and accurate Mach timebase scaling.

## Impact

- `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/main.rs`, `src/bin/helper.rs`, `src/engine.rs`, `src/mac/shell/windows.rs`.
- `scripts/package-macos.sh` and macOS acceptance/measurement scripts under `scripts/`.
- Zero behavioral regression for Intel macOS (`x86_64-apple-darwin`) and Windows x64 (`x86_64-pc-windows-msvc`).
