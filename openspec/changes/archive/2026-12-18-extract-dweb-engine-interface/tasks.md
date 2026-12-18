# Tasks

## 1. Governance and OpenSpec setup

- [x] 1.1 Create project-level `AGENTS.md` aligned with OpenSpec delivery and the `NSH UI + dweb-core + engine adapters` architecture.
- [x] 1.2 Create and validate the `extract-dweb-engine-interface` OpenSpec change (`proposal.md`, `design.md`, `tasks.md`, and `specs/dweb-engine-interface/spec.md`).

## 2. Engine-neutral core and interface layer (`src/engine/`)

- [x] 2.1 Add `EngineCapabilities` and `EngineKind` runtime capability descriptors in `src/engine/capabilities.rs`.
- [x] 2.2 Add `DocumentLifecycle`, JavaScript operation request/outcome contracts, and the `ScriptEngine` trait in `src/engine/javascript.rs`.
- [x] 2.3 Add engine-neutral `PortBridge<E>` and canonical `message_ports.js` in `src/engine/ports.rs` with document-generation enforcement and clean disposal on drop.
- [x] 2.4 Add `ProfileSessionCore`, `OriginRegistration`, and `PendingProfiles<C>` in `src/engine/profiles.rs`.
- [x] 2.5 Add `LocalResourceResponse`, security/CSP header synthesis, `Range`/`If-Range` normalization, local page/module/bundle responders, and `NavigationDecision` routing in `src/engine/local.rs`.

## 3. Shared CEF adapter (`src/engine/cef/`)

- [x] 3.1 Implement `CefScripts` / `CefScriptView` (`src/engine/cef/javascript.rs`) wrapping CEF DevTools protocol requests, timeouts, UI-thread deferred delivery, and `ScriptEngine`.
- [x] 3.2 Implement CEF `CefPorts` binding (`src/engine/cef/ports.rs`) over `PortBridge<CefScriptView>`.
- [x] 3.3 Implement CEF `ResourceHandler` / `SchemeHandlerFactory` / `RangeRequest` adapters (`src/engine/cef/local.rs`) backed by `engine::local`.
- [x] 3.4 Implement CEF `CefSession` and request-context registration helpers (`src/engine/cef/profiles.rs`) backed by `engine::profiles` and `engine::cef::local`.

## 4. Rewire macOS and Windows hosts without changing CEF behavior

- [x] 4.1 Rewire `src/mac/shell/{javascript,ports,profiles,local}.rs` to delegate to `fde2e_browser::engine` and `fde2e_browser::engine::cef`, removing duplicate `src/mac/shell/message_ports.js`.
- [x] 4.2 Rewire `src/windows/{javascript,ports,profiles,local}.rs` to delegate to `fde2e_browser::engine` and `fde2e_browser::engine::cef`, removing duplicate `src/windows/message_ports.js`.
- [x] 4.3 Verify all macOS and Windows acceptance modules, shell handlers, and error strings remain intact.

## 5. Verification and documentation

- [x] 5.1 Add comprehensive unit tests for `engine::capabilities`, `engine::javascript`, `engine::ports` (using a mock `ScriptEngine`), `engine::profiles`, and `engine::local`.
- [x] 5.2 Run `cargo fmt --all --check`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `x86_64-apple-darwin` cross-target `cargo check`/`clippy`, and `openspec validate --all --strict`.
- [x] 5.3 Verify Windows x64 native build, unit tests, clippy, CEF 156.0.31 packaging (`scripts/package-windows.ps1`), and live interactive desktop acceptance (`scripts/test-windows-windows.ps1`) on `BFS-windows`.
