# macos-cef-host Specification

## Purpose

Provide the macOS x64 Rust host, shared nightly build storage and a reproducible acceptance check for the bundled official CEF runtime.

## Requirements

### Requirement: Launch the official Chromium engine on Intel macOS

The desktop application SHALL load the checksum-pinned official CEF 156.0.35 framework matching the host architecture (`x86_64` or `arm64`), validate its C API compatibility, and open an Alloy browser window on macOS.

#### Scenario: Render a local webpage

- **WHEN** the bundled application for Intel (`x86_64`) or Apple Silicon (`arm64`) macOS is launched with a loopback HTTP URL
- **THEN** the CEF sandboxed renderer SHALL execute page JavaScript and produce a webpage frame callback

### Requirement: Close the CEF runtime cleanly

The desktop host SHALL finish the CEF shutdown sequence after the last browser closes.

#### Scenario: Finish the test window

- **WHEN** the local acceptance page reports its JavaScript and frame result and its browser closes
- **THEN** the process SHALL exit successfully

### Requirement: Use nightly Cargo shared object storage

The repository SHALL pin a nightly Rust toolchain and enable Cargo shared object storage in its project configuration.

#### Scenario: Build from the project directory

- **WHEN** Cargo runs from the project directory
- **THEN** the pinned nightly toolchain SHALL read the shared object storage setting

### Requirement: Package using an installed pinned nightly

The macOS packaging script SHALL detect the host architecture (`x86_64` or `arm64`), select the matching Rust target and distinct checksum-pinned official CEF 156.0.35 archive, and build with the repository's pinned nightly toolchain when its binaries remain installed but the default Rustup shim is unavailable.

#### Scenario: Missing default Cargo shim

- **WHEN** an executable Cargo and rustc exist under the installed pinned nightly for the host macOS architecture and the login shell cannot resolve Cargo
- **THEN** packaging uses that exact toolchain for the locked build and target directory lookup without editing the login shell or global settings

#### Scenario: Package native Apple Silicon bundle

- **WHEN** `./scripts/package-macos.sh` runs on an `arm64` macOS host
- **THEN** it builds `aarch64-apple-darwin`, verifies the pinned `macosarm64` CEF 156.0.35 archive SHA-256, embeds arm64 host/helper binaries and framework, and passes strict deep `codesign` verification
