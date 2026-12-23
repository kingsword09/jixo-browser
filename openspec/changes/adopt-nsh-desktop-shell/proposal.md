# Proposal

## Why

Phase 1 extracted `src/engine/` and the shared `src/engine/cef/` adapter, and macOS arm64 CEF host support is now in place. However, both `src/mac/` and `src/windows/` still construct browser windows, bottom tab strips, address editors, navigation buttons, and popup menus via Chromium CEF Views (`window_create_top_level`, `browser_view_create`, `panel_create`, `textfield_create`, `label_button_create`), duplicating chrome implementation per platform and tightly coupling the UI shell to CEF's internal message loop (`run_message_loop()`).

Phase 2 adopts NSH (`0.10.1`) strictly as the shared cross-platform native UI shell (`src/ui/`) while keeping CEF as the embedded desktop `DWebEngine` through a registered NSH `NativeComponent` (`"dweb.cef_view"`) and CEF's external message pump. This decouples browser chrome and management UI from CEF Views while achieving macOS (`arm64` / `x86_64`) and Windows (`x86_64`) feature and acceptance parity.

## What Changes

- Add NSH (`0.10.1`) pure-Rust dependencies (`nsh-core`, `nsh-base`, `nsh-engine` with `default-features = false`, plus target-gated `nsh-platform-macos` and `nsh-platform-windows` with `default-features = false`) and lock `Cargo.lock`.
- Introduce a shared cross-platform NSH UI shell layer (`src/ui/`) that owns browser chrome and management UI in pure Rust:
  - Bottom tab strip (`60pt`) with deterministic visible-tab windowing, resize-reuse tracking, new-tab, tab switch/close, and active-tab address editing.
  - Navigation controls (`←`, `→`, `↻`), tab overview menu, overflow menu, and app settings / management view using native popup menus (`popup_menu` / `popup_menu_at`) and NSH layout/input primitives.
  - Typed `HostChannel` event/command protocol bridging the NSH engine thread and the host UI/main thread cleanly without leaking CEF or OS handles into `src/ui/`.
  - Embedded `native("dweb.cef_view")` viewport element hosted inside the shell layout.
- Introduce a deterministic, unit-tested CEF external message pump scheduler (`src/engine/cef/pump.rs`) coordinating `Settings { external_message_pump: 1 }`, `BrowserProcessHandler::on_schedule_message_pump_work`, delayed timers, re-entrancy guards, and clean shutdown.
- Migrate the macOS host (`src/mac/`) off CEF Views onto host-owned `NSWindow` + embedded `nsh_platform_macos::AppView` + registered `"dweb.cef_view"` `NativeComponent` hosting CEF Alloy child browsers (`WindowInfo::set_as_child` + `browser_host_create_browser_sync`), driven by `DesktopApplication` (`NSApplication::run`) and a macOS main-thread external pump driver (`CFRunLoopTimer` / `NSRunLoopCommonModes`). Preserve transparent full-size titlebars, per-app titlebar settings accessories, Reduce Motion behavior, fullscreen/minimize transitions, and floating `NSPanel` hosting for the shared NSH taskbar root.
- Migrate the Windows host (`src/windows/`) off CEF Views onto host-owned Win32 top-level `HWND`s + embedded `nsh_platform_windows::AppView` + registered `"dweb.cef_view"` `NativeComponent` (returning a child container `HWND` and handling `window_placed`) hosting CEF Alloy child browsers (`WindowInfo::set_as_child` + `browser_host_create_browser_sync`), driven by main-thread `OleInitialize` + `GetMessageW` + message-only Win32 pump `HWND`. Migrate `src/windows/taskbar.rs` off CEF Views onto a Win32 topmost `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` surface hosting NSH UI so zero CEF Views APIs remain.
- Keep all existing macOS and Windows acceptance contracts, DWebView semantics (profiles, local origins, JS, MessagePorts, downloads, bundles, manager, links, Desk), and clean `cef::shutdown()` behavior green on both platforms.
- Restore the floating taskbar's native fidelity in the shared NSH root (`src/ui/taskbar.rs`): bundled SVG icons through the `nsh-core` `svg` feature, stably tinted initial tiles, active markers, a Desk grid button, a native `关闭{name}` context menu, geometry shared from `src/taskbar.rs` by the root and both hosts, the macOS sidebar material, a solid appearance-following Windows surface, grip drag / edge snap / double-click fold on both desktop hosts, and a bounds report so live acceptance presses the rendered controls with native pointer events instead of dispatching taskbar commands directly.
- Complete the Windows host as designed: keyboard accelerators in the message loop, chrome re-layout on window and DPI size changes, and delayed pump work on a message-only pump `HWND` (`SetTimer` / `KillTimer`).

## Capabilities

### New Capabilities
- `nsh-desktop-shell`: Defines the shared pure-Rust NSH desktop UI shell, the `"dweb.cef_view"` native component viewport boundary, CEF external message pump lifecycle coordination, and macOS/Windows native host windowing parity without CEF Views.

### Modified Capabilities

## Impact

- New shared UI module `src/ui/` (`mod.rs`, `model.rs`, `chrome.rs`, `taskbar.rs`), the platform-neutral taskbar geometry in `src/taskbar.rs`, and shared CEF pump scheduler `src/engine/cef/pump.rs`.
- Refactored macOS host (`src/mac.rs`, `src/mac/shell.rs`, `src/mac/shell/windows.rs`, `src/mac/shell/controls.rs`, `src/mac/shell/taskbar.rs`, acceptance hooks) and Windows host (`src/windows.rs`, `src/windows/shell.rs`, `src/windows/shell/windows.rs`, `src/windows/controls.rs`, `src/windows/taskbar.rs`, acceptance hooks) eliminating CEF Views (`window_create_top_level`, `browser_view_create`, `panel_create`, `textfield_create`, `label_button_create`, `menu_model_create`).
- Updated `Cargo.toml` and `Cargo.lock` with NSH `0.10.1` crates (the `nsh-core` `svg` feature enabled) and the `windows-sys` DWM feature for rounded taskbar corners.
- Full verification across `cargo fmt`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `x86_64-apple-darwin` cross-check, macOS arm64 live acceptance scripts, and Windows x64 (`BFS-windows`) live acceptance suite.
