# Design

## Context

`fde2e-browser` currently ships two CEF 156 hosts (`src/mac/` for macOS x64 and `src/windows/` for Windows x64) that share core crates (`src/profile.rs`, `src/navigation.rs`, `src/javascript.rs`, `src/message.rs`, `src/bundle.rs`, `src/library.rs`, `src/modules.rs`, `src/apps.rs`) but duplicate nearly identical CEF engine implementations in `javascript.rs`, `ports.rs`, `profiles.rs`, `local.rs`, and `message_ports.js`.

Following the target `NSH UI + dweb-core + engine adapters` roadmap, Phase 1 isolates engine operations behind a clean Core + Engine API + CEF Adapter split while keeping all existing CEF UI/shell wiring and acceptance harnesses working identically as the regression baseline.

## Goals / Non-Goals

**Goals:**
- Define engine-neutral Rust traits and value types in `src/engine/` with zero dependency on `cef`, `objc2`, or `windows-sys`.
- Separate platform-neutral logic from CEF bindings across all four target areas:
  1. **JavaScript (`engine::javascript`)**: document-generation & view-closed lifecycle state (`DocumentLifecycle`), operation/timeout/completion contract, and the `ScriptEngine` trait (document-start installation, async evaluation, opaque renderer object retention/invocation/disposal).
  2. **MessagePorts (`engine::ports`)**: engine-neutral `PortBridge` built on `ScriptEngine` + `DocumentLifecycle` + `crate::message::{Scope, Command, Reply}` with canonical `message_ports.js`, strict document-generation guarding, and deterministic disposal on drop.
  3. **Profiles (`engine::profiles`)**: engine-neutral `ProfileSessionCore` (profile identity, library opening/in-memory private isolation, module registry setup, app-host resolution, DWeb link parsing, bundle origin reservation plan, and pending-profile coalescing queue `PendingProfiles<C>`).
  4. **Local resources & navigation (`engine::local`)**: engine-neutral `LocalResourcePlan` / `ResolvedAsset` (CSP policies, Content-Type/charset/Range headers, `If-Range` / `Range` normalization, bundle denial fallback, module/desk/library response synthesis, and `NavigationDecision` classification for manager actions, `dweb:` links, app-origin isolation, and library origin actions).
  5. **Runtime capabilities (`engine::capabilities`)**: `EngineCapabilities` struct reporting actual backend features (document-start scripts, async JS, binary MessagePort, virtual HTTPS module origins, persistent profiles, private sessions, download control, offscreen rendering, shared buffers) so higher layers never branch on OS/platform names.
- Provide a single shared CEF adapter under `src/engine/cef/` gated on `cfg(any(all(target_os = "macos", target_arch = "x86_64"), all(target_os = "windows", target_arch = "x86_64")))` so both macOS and Windows hosts reuse one CEF implementation for JavaScript, MessagePorts, Profile contexts/sessions, and Local resource/range handling.
- Keep `src/mac/shell/{javascript,ports,profiles,local}.rs` and `src/windows/{javascript,ports,profiles,local}.rs` as thin host glue delegating to `fde2e_browser::engine` and `fde2e_browser::engine::cef`, preserving exact CEF thread safety, error strings, and acceptance behavior.

**Non-Goals:**
- Do not introduce NSH dependencies, replace CEF Views, or change the macOS/Windows event loops in Phase 1 (scheduled for Phase 2).
- Do not add WebView2, Android WebView, WKWebView, or WebKitGTK adapters yet (Phases 3–4).
- Do not introduce shared-memory Ring Buffers (Phase 5).
- Do not modify persisted SQLite/profile directory layouts, bundle formats, CLI flags, or existing CEF acceptance semantics.
- Do not change Cargo.lock dependencies (preserve `--locked` builds).

## Decisions

### 1. Keep Core + Engine API + CEF Adapter inside `fde2e-browser` library (`src/engine/`) in Phase 1
- **Rationale**: Keeping `src/engine/` inside the existing crate avoids disrupting Cargo.lock, `scripts/package-macos.sh`, `scripts/package-windows.ps1`, `build.rs`, or the Windows `cdylib` bootstrap (`RunWinMain`), while establishing exact module boundaries ready to split into workspace crates (`dweb-core`, `dweb-engine-api`, `dweb-engine-cef`) in Phase 2 when NSH enters.
- **Alternative**: Creating a multi-crate Cargo workspace immediately. Rejected for Phase 1 because it changes build/packaging scripts (`cargo metadata`, target paths, `Cargo.lock`) without adding Phase 1 functional value and increases regression risk on Windows/macOS packaging.

### 2. Separate `DocumentLifecycle` and `ScriptEngine` so `PortBridge` is 100% engine-neutral
- **Rationale**: Previously, `ports.rs` imported `cef::*` directly only to check `browser.is_valid()` and execute `Runtime.callFunctionOn` / `Runtime.releaseObject` in `Drop`. By adding `release_object` (with optional dispose call) onto the `ScriptEngine` trait and moving document-generation / closed checks into `DocumentLifecycle`, `PortBridge<E: ScriptEngine>` becomes completely engine-neutral and unit-testable with a mock `ScriptEngine` on any host architecture (including macOS arm64).
- **Behavior parity**: On CEF, `CefScriptHost::release_object` executes the exact same `Runtime.callFunctionOn("function() { this.dispose(); }")` + `Runtime.releaseObject` calls on the valid browser host when the document generation still matches, preserving exact CEF semantics.

### 3. Extract `ProfileSessionCore` and `PendingProfiles<C>` while keeping CEF `RequestContext` in `engine::cef::profiles`
- **Rationale**: Opening `Library` (persistent vs in-memory), computing `Registry` permissions (desktop/management enablement), resolving `app_host`, computing which origins must be reserved vs served with a `Bundle`, and coalescing concurrent profile open requests are 100% platform-neutral. Only creating/initializing `cef::RequestContext` and invoking `register_scheme_handler_factory` belong in `engine::cef`.

### 4. Extract `LocalResourceResponse` and `NavigationDecision` into `engine::local`
- **Rationale**: All local page policies (`LIBRARY_POLICY`, `DESK_POLICY`, `MODULE_POLICY`, `BUNDLE_POLICY`), bundle 404 denial, `If-Range` / `Range` selection, MIME/charset header formatting (`Content-Type`, `Accept-Ranges`, `Content-Length`, `Content-Range`, security headers), and `on_before_browse` / `on_open_urlfrom_tab` routing rules are pure Rust logic. Moving them to `engine::local` lets `engine::cef::local` become a thin CEF `SchemeHandlerFactory` / `ResourceRequestHandler` / `ResourceHandler` adapter and lets future WebView2 / WKWebView / Android WebView adapters reuse the exact same response headers and navigation rules.

### 5. Deduplicate macOS and Windows CEF engine modules via `fde2e_browser::engine::cef`
- **Rationale**: Diffing `src/mac/shell/{javascript,ports,profiles,local}.rs` against `src/windows/{javascript,ports,profiles,local}.rs` shows they are ~98% identical (only visibility modifiers and one Windows acceptance log line differ). Sharing `engine::cef` eliminates duplication immediately and ensures both hosts share the same CEF adapter baseline.

## Risks / Trade-offs

- **Windows cross-compilation on Apple Silicon host**: On this macOS arm64 machine, `x86_64-apple-darwin` compiles/checks cleanly via Rustup, whereas `x86_64-pc-windows-msvc` fails inside `libsqlite3-sys`'s C compiler (`cc` lacks Windows SDK `stdlib.h`). We must carefully verify Windows-only code paths via static review and shared `engine::cef` compilation on `x86_64-apple-darwin` (where `engine::cef` is compiled and type-checked identically for both platforms), and explicitly report the Windows MSVC compilation limit.
- **Exact error string preservation**: Existing CEF acceptance tests match exact error messages (`"View closed"`, `"Document replaced"`, `"JavaScript evaluation timed out"`, `"JavaScript agent detached"`, `"Closed or transferred"`). Core and CEF adapter tests must pin these exact strings so no acceptance assertion breaks.
- **No behavioral drift in CEF callbacks**: Deferred UI-thread delivery via `post_task(ThreadId::UI, ...)` and non-reentrant `RefCell` borrows must remain strictly preserved in `engine::cef`.
