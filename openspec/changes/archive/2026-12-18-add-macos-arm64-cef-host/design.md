# Design

## Context

`fde2e-browser` pins CEF `156.0.35+gee5e2fa+chromium-156.0.8078.149` (Rust crate `cef 156.7.0+156.0.31`) on macOS, whose `cef-dll-sys` crate already ships complete `aarch64_apple_darwin` bindings and shares the exact same `cef_api_hash(15600, 0)` value (`e01e9208f887490aa249d57f56761ab9c0c3f7ac`) across `macosx64` and `macosarm64`.

However, compilation and runtime scripts currently reject Apple Silicon in four places:
1. Cargo/Rust `cfg` gates only match `all(target_os = "macos", target_arch = "x86_64")`.
2. `build.rs` only links `-framework Chromium Embedded Framework` for `x86_64-apple-darwin`.
3. `scripts/package-macos.sh` exits on non-`x86_64` hosts and only lists the `macosx64_client` archive.
4. Timing and measurement code assumes Intel's 1:1 `mach_absolute_time` tick-to-nanosecond ratio (`rusage_info_v2` CPU ticks and `mach_absolute_time()` fullscreen transition timestamps), whereas Apple Silicon uses a 24 MHz clock (`numer = 125, denom = 3`).

## Goals / Non-Goals

**Goals:**
- Compile, sign, package, and verify native `aarch64-apple-darwin` builds on Apple Silicon macOS with the official `cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_macosarm64_client.tar.xz` archive (SHA-256 `7ee976bc6e961fc0123d065ba0dd62db8f617f79235040f866df1d68acd7974b`).
- Preserve `x86_64-apple-darwin` compilation, packaging configuration, and `x86_64-pc-windows-msvc` parity without regressions.
- Convert Mach ticks using `mach_timebase_info` so timing metrics are accurate on both Intel and Apple Silicon.
- Report the real architecture (`arm64` vs `x64`) in acceptance and measurement output.

**Non-Goals:**
- Universal (`lipo`) fat binary packaging; each host builds and packages its native architecture cleanly.
- Renaming the bundle identifier or product name (`Fde2e Browser`), which stays deferred to its own change.
- Introducing the NSH UI shell itself (tracked as the subsequent Phase 2 OpenSpec change once native macOS arm64 CEF acceptance is green).

## Decisions

1. **Architecture gating via `any(target_arch = "x86_64", target_arch = "aarch64")` on `target_os = "macos"`**:
   - Applied consistently in `Cargo.toml`, `build.rs`, `src/main.rs`, `src/bin/helper.rs`, and `src/engine.rs`.
   - Keeps non-macOS/non-Windows targets building the engine-neutral library cleanly.
2. **Per-architecture pinned CEF 156.0.35 archives in `scripts/package-macos.sh`**:
   - `x86_64`: `x86_64-apple-darwin`, `cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_macosx64_client.tar.xz`, SHA-256 `09c9b8a5cd105b6f785e6d2b5a58833e2fd409715dd34a78b444ea381556fe07`.
   - `arm64`: `aarch64-apple-darwin`, `cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_macosarm64_client.tar.xz`, SHA-256 `7ee976bc6e961fc0123d065ba0dd62db8f617f79235040f866df1d68acd7974b`.
   - Never reuse an Intel archive on arm64 or vice versa.
3. **Accurate Mach timebase scaling**:
   - In `src/mac/shell/windows.rs`, compute `end_ns` by multiplying `mach_absolute_time()` with `mach_timebase_info_data_t` (`numer / denom` using `u128` to prevent overflow).
   - In `scripts/reference-fullscreen-macos.swift`, apply the same `mach_timebase_info` conversion already used in `scripts/sample-window-frames-macos.swift`.
   - In `scripts/measure-macos.py`, query `mach_timebase_info` via `ctypes` and scale `rusage_info_v2` `user`/`system` ticks into nanoseconds before computing CPU percentages.
4. **Runtime architecture labels in acceptance/measurement scripts**:
   - Acceptance scripts print `macOS {arch} acceptance passed: ...` (`x64` on `x86_64`, `arm64` on `arm64`).
   - Measurement scripts accept `platform.machine() in ("x86_64", "arm64")` on Darwin.

## Risks / Trade-offs

- **Apple Silicon ad-hoc codesigning & CEF sandbox**: Ad-hoc `codesign --force --sign -` must sign all CEF dylibs, the framework, every helper `.app`, and the outer `.app` bundle; verified via `codesign --verify --deep --strict` plus live sandboxed smoke runs.
- **Intel macOS runtime verification**: This machine is Apple Silicon (`arm64`), so `x86_64-apple-darwin` is verified via cross-target `cargo check`/`clippy` while native runtime acceptance executes on `arm64`.
