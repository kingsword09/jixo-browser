# Proposal

## Why

The repository and product are now `jixo-browser`, but the Cargo package, executable names, macOS and Windows application identity, environment switches, internal origins, scripts, tests, and documentation still use the retired `fde2e` name. Two identities make acceptance scripts and packaged artifacts target different names than the repository, keep user data under an obsolete directory, and leave the public documentation inconsistent with the shipped application.

## What Changes

- Rename the Cargo package to `jixo-browser`, the library crate to `jixo_browser`, the main binary to `jixo-browser`, and the CEF helper to `jixo-cef-helper`.
- Rename the macOS application bundle to `Jixo Browser.app`, its helper bundles, and its bundle identifier to `com.jixoai.browser`. Rename the Windows package to `Jixo Browser Windows x64`.
- Rename the default profile data directory to `Jixo Browser` without migrating legacy `Fde2e Browser` data.
- Rename build and runtime environment switches from `FDE2E_*` to `JIXO_*`.
- Rename the internal browser library origin from `https://browser.fde2e.invalid/` to `https://browser.jixo.invalid/`.
- Rename native window classes, Objective-C selectors, single-instance mutex, temporary directory prefixes, diagnostic prefixes, acceptance titles, and measurement labels.
- Update packaging scripts, acceptance scripts, Swift helpers, README, and current documentation to the new names.
- Preserve archived OpenSpec changes and committed measurement evidence under `docs/evidence/` as historical records of runs performed under the previous identity.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-startup-diagnostics`: the opt-in structured startup trace switch changes from `FDE2E_STARTUP_TRACE` to `JIXO_STARTUP_TRACE`.

## Impact

- `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/lib.rs`, and every platform host module that references the crate name or application identity.
- macOS packaging and acceptance scripts under `scripts/`, including the app path, bundle identifier checks, helper process names, and temporary directory prefixes.
- Windows packaging and acceptance scripts, including the release library name, package directory, executable name, Win32 window classes, and single-instance mutex.
- README, current operational documentation, and the startup trace specification.
- No CEF version, toolchain, DWeb module ID, routing behavior, or user-visible feature change. Legacy `Fde2e Browser` profiles and installs are intentionally not migrated: the renamed application starts with a fresh data directory and bundle identity.
