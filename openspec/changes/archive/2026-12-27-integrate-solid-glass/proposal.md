# Integrate Solid Glass into the NSH browser shell

## Why

The browser already uses NSH for its native cross-platform shell, while its shared browser chrome is a bespoke Rust component tree. Adopting the public Solid Glass layer will establish a reusable design system for NSH surfaces and controls. The component release targets NSH 0.11.0, so the browser's NSH runtime needs a coordinated version upgrade before the UI source can be consumed.

## What changes

- Pin the public Solid Glass source and theme to a tagged release and consume only its supported library layer.
- Upgrade the project's NSH runtime crates together to 0.11.0 and enable only the runtime features needed to mount the compiled TSX UI.
- Move browser chrome presentation into a Solid Glass-backed NSH root while keeping browser state, CEF integration and native window ownership in Rust.
- Retain the existing typed host protocol and the `dweb.cef_view` native component boundary, adapting the UI side as required for the NSH 0.11.0 JavaScript bundle contract.
- Verify the macOS and Windows host behavior and document any platform checks that cannot run locally.

## Capabilities

### New capabilities
- `nsh-browser-shell`: Solid Glass browser chrome running on the NSH 0.11.0 runtime with Rust-owned browser semantics and native CEF hosting.

### Modified capabilities
- None.

## Impact

- `Cargo.toml`, `Cargo.lock`, UI asset/build integration, `src/ui/`, macOS and Windows NSH host mounting as needed, documentation and an OpenSpec capability specification.
- The CEF engine adapter, profile storage and browser core semantics are not intended to change.
