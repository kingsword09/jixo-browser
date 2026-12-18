# Proposal

## Why

The browser is moving toward the `NSH UI + dweb-core + engine adapters` architecture so that NSH can host cross-platform native UI while CEF, WebView2, WKWebView, Android WebView, and WebKitGTK implement a shared web-engine contract. Today, `javascript.rs`, `ports.rs`, `profiles.rs`, and `local.rs` are duplicated across `src/mac/shell/` and `src/windows/` with core DWebView semantics tightly coupled to CEF types. Before introducing NSH or additional WebView engines, Phase 1 must extract the engine interface and separate platform-neutral core logic from the shared CEF adapter without changing existing CEF behavior.

## What Changes

- Introduce an engine-neutral `dweb-engine-api` / core boundary (`src/engine/`) defining runtime `EngineCapabilities`, document-generation tracking, JavaScript execution/object-retention/document-start contracts, scoped MessagePort lifecycle orchestration, profile session metadata/policy planning, local resource response planning (including CSP, MIME/charset, Range/If-Range, library, module, and bundle origin reservation), and navigation interception classification.
- Introduce a shared CEF engine adapter (`src/engine/cef/`) compiled for CEF targets (`macos/x86_64` and `windows/x86_64`) that implements the extracted engine contracts for JavaScript (`Scripts`), document-scoped MessagePorts (`Ports`), profile request contexts and local origin registration, and CEF resource/range handlers.
- Rewire both `src/mac/shell/` and `src/windows/` (`javascript.rs`, `ports.rs`, `profiles.rs`, `local.rs`) to consume the extracted Core and CEF Adapter layers while preserving every existing CEF behavior, callback thread-safety rule, and acceptance flow unchanged.
- Add project-level `AGENTS.md` enforcing OpenSpec-driven delivery and the `NSH UI + dweb-core + engine adapters` layering discipline.
- Add comprehensive deterministic Rust unit tests covering all extracted core contracts and engine-neutral state machines.

## Capabilities

### New Capabilities
- `dweb-engine-interface`: Defines the engine-neutral DWebEngine contract, runtime capability reporting, core JavaScript/MessagePort/Profile/Local-Resource/Navigation abstractions, and shared CEF adapter boundary without altering existing CEF runtime behavior.

### Modified Capabilities

## Impact

- New engine-neutral core module `src/engine/` and shared CEF adapter `src/engine/cef/` in `fde2e-browser` (`src/lib.rs`).
- Deduplicated thin host wrappers in `src/mac/shell/{javascript,ports,profiles,local}.rs` and `src/windows/{javascript,ports,profiles,local}.rs`, plus single canonical `message_ports.js` source owned by the engine layer.
- New repository-level `AGENTS.md`.
- Zero behavioral regressions for macOS x64 and Windows x64 CEF builds, packaging, and acceptance suites.
