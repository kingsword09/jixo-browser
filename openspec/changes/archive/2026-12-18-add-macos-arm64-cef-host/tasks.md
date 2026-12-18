# Tasks

## 1. Enable macOS arm64 compilation and linking

- [x] 1.1 Update `Cargo.toml` and `build.rs` to enable macOS CEF/AppKit dependencies and framework linking for both `x86_64-apple-darwin` and `aarch64-apple-darwin`.
- [x] 1.2 Update `src/main.rs`, `src/bin/helper.rs`, and `src/engine.rs` `cfg` gates to include `all(target_os = "macos", target_arch = "aarch64")`.
- [x] 1.3 Fix Mach timebase scaling in `src/mac/shell/windows.rs`, `scripts/reference-fullscreen-macos.swift`, and `scripts/measure-macos.py` for non-1:1 Apple Silicon clocks.

## 2. Support native macOS arm64 packaging and scripts

- [x] 2.1 Update `scripts/package-macos.sh` to detect `uname -m` (`x86_64` / `arm64`), select the matching Rust target and checksum-pinned official CEF 156.0.35 archive, and preserve deep codesign verification.
- [x] 2.2 Update macOS acceptance and measurement scripts (`smoke-macos.py`, `test-bundle-macos.py`, `test-manager-macos.py`, `test-windows-macos.py`, `test-drag-macos.py`, `measure-*.py`) to support both `x86_64` and `arm64` and report the runtime architecture.

## 3. Verification and acceptance on Apple Silicon macOS

- [x] 3.1 Verify `cargo fmt --all --check`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, and cross-target `cargo check`/`clippy` for `x86_64-apple-darwin`.
- [x] 3.2 Run `./scripts/package-macos.sh` on macOS arm64 and verify `file`, `lipo -info`, and `codesign --verify --deep --strict` on the host binary, CEF framework, and helper bundles.
- [x] 3.3 Run the macOS acceptance suites (`smoke-macos.py` all modes, `test-bundle-macos.py`, `test-manager-macos.py`, `test-windows-macos.py`) on the signed arm64 app and verify `openspec validate --all --strict`.
