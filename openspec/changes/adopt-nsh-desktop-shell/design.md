# Design: Adopt NSH Cross-Platform Desktop Shell + CEF NativeComponent

## Architectural Boundary (`NSH UI + dweb-core + engine adapters`)

- **NSH (`src/ui/`) owns native chrome and management UI only**:
  - Bottom 60pt tab strip, visible-tab windowing, active-tab address editor, navigation buttons (`←`, `→`, `↻`), overflow menu, tab overview menu, and app settings / management overlay/panel.
  - Pure Rust `nsh_core::prelude::*` root component (`BrowserShellRoot`) loaded via `nsh_engine::App::Rust(Root::new::<BrowserShellRoot>(...))` with `default-features = false` (no QuickJS, no WebView2, no shader/media features).
  - Strictly engine-neutral: `src/ui/` never imports `cef`, `objc2`, or `windows`. All communication with the host shell crosses typed JSON messages over `nsh_engine::HostChannel`.
- **CEF remains the desktop `DWebEngine` (`src/engine/cef/`)**:
  - Embedded inside NSH layouts through a registered `NativeComponent` named `"dweb.cef_view"`.
  - All Phase 1 engine abstractions (`Scripts`, `Ports`, `Profiles`, `Local`, downloads, bundles, DWeb links) remain intact.

## Main-Thread Event Loop & CEF External Message Pump

### Why Embedded `AppView` + External Pump (Not `nsh::run_app` or `cef::run_message_loop`)
1. `nsh_platform_windows::run_app` creates a separate UI thread and terminates with `std::process::exit`, bypassing `cef::shutdown()`.
2. `nsh_platform_macos::run_app` takes over `NSApplication` and its delegate, conflicting with `DesktopApplication` (`CefAppProtocol` / `CrAppProtocol` / `CrAppControlProtocol`, shortcut interception, and floating taskbar hit handling).
3. `cef::run_message_loop()` owns the OS loop directly and assumes CEF-managed loop teardown, whereas an external pump integrates cleanly with both AppKit (`NSApplication::run`) and Win32 (`GetMessageW`) while keeping `AppView` commits (`DispatchQueue::main` on macOS, `WM_NSH_WAKE` on Windows) responsive on the single UI/main thread.

### Shared Pump State Machine (`src/engine/cef/pump.rs`)
- Thread-safe state (`Mutex<PumpState>`) driven by `BrowserProcessHandler::on_schedule_message_pump_work(&self, delay_ms: i64)` from any CEF thread.
- Tracks:
  - `active`: whether pumping is enabled (cleared before `cef::shutdown()`).
  - `in_work`: re-entrancy guard while inside `cef::do_message_loop_work()`.
  - `pending_immediate`: immediate work requested while busy or scheduled.
  - `scheduled_deadline: Option<Instant>`: earliest pending delayed timer so earlier requests tighten the timer and redundant later requests coalesce.
- Deterministic decisions (`PumpPlan`: `RunSoon`, `ScheduleAfter(Duration)`, `Noop`) tested without platform timers.
- **macOS driver**: Uses a main-run-loop timer (`CFRunLoopTimer` / `NSTimer` added to `NSRunLoopCommonModes`) plus main-queue dispatch so live window drag, resize, and menus continue pumping CEF.
- **Windows driver**: Uses a message-only Win32 window (`HWND_MESSAGE`) with `WM_CEF_PUMP` (`PostMessageW`) for immediate dispatch and `SetTimer` / `KillTimer` for delayed work, serviced inside the host's main-thread `GetMessageW` loop alongside `WM_NSH_WAKE`.

## Host Windowing & `"dweb.cef_view"` NativeComponent

### Surface Model (Both Platforms)
- Each application surface (`Desk`, `Browser`, `JMM`, installed PLAOC apps) is a host-owned top-level native window containing an embedded NSH `AppView` filling its content/client area.
- The NSH root lays out a vertical flex container:
  1. Top/main viewport (`flex_1`, `w_full`): `native("dweb.cef_view").prop("surfaceKey", surface_key)`.
  2. Optional bottom browser chrome bar (`h(px(60.0))`, shown when `show_chrome == true`, i.e., `Browser` surface): navigation buttons, tab strip or inline address editor, overview button, overflow menu button, and optional settings bar/sheet.
- Keeping the browser chrome strictly outside the `"dweb.cef_view"` bounds prevents Win32 child-HWND airspace occlusion; native menus (`popup_menu_at`) and separate host windows render cleanly above child HWNDs.

### Child Browser Lifecycle (No CEF Views)
- Tabs store `browser: Browser` instead of `BrowserView`.
- Creating a tab attaches a CEF Alloy child browser directly to the surface's `"dweb.cef_view"` container handle (`NSView*` on macOS, container `HWND` on Windows) using `WindowInfo::default().set_as_child(parent, &bounds)` with `RuntimeStyle::ALLOY` and `browser_host_create_browser_sync(...)` on the UI thread (with fallback handling for popups created via `on_before_popup`).
- Tab switching toggles native visibility (`setHidden(false/true)` on macOS, `ShowWindow(SW_SHOW / SW_HIDE)` on Windows), resizes the active child browser to match the container bounds, calls `host.was_hidden(0/1)` / `set_focus`, and notifies `HostChannel` with the updated `ChromeSnapshot`.
- Tab close calls `host.try_close_browser()`; in `LifeSpanHandler::do_close`, detaching/hiding the child view and returning `0` lets CEF destroy only the child browser without closing the host top-level window. When `BROWSERS` reaches `0`, the host stops all `AppView`s, stops the external pump, exits the main event loop, and calls `cef::shutdown()`.
- Popup windows (`target=_blank`): `on_before_popup` first checks PLAOC `intercept_app`; for allowed browser popups, it configures `window_info.set_as_child(container, &bounds)` with `RuntimeStyle::ALLOY`, attaches `DesktopClient`, and records pending popup metadata so `on_after_created` inserts and selects the new tab in `Shell`.

### Platform Specifics
- **macOS (`src/mac/`)**:
  - Host creates `NSWindow` with `NSWindowStyleMask::Titled | Closable | Miniaturizable | Resizable | FullSizeContentView`, `titlebarAppearsTransparent = true`, `titleVisibility = Hidden`, custom `NSWindowDelegate` (handling close, resize, move, key/main activation, minimize/deminiaturize, fullscreen enter/exit, and Reduce Motion `animationBehavior`), and `NSTitlebarAccessoryViewController` for per-app settings button (Browser/JMM/Apps).
  - `window.setContentView(Some(&app_view.view()))`.
  - `"dweb.cef_view"` `NativeComponent` returns a host-registered container `NSView` (with `postsFrameChangedNotifications = true` or frame observer / custom `NSView` subclass overriding `setFrameSize:` / `layout` so CEF child views immediately match the container bounds on every layout pass!).
  - Floating taskbar uses a non-activating `NSPanel` (`isFloatingPanel`, `hidesOnDeactivate = false`) hosting the shared `nsh_platform_macos::AppView` and `taskbar_root`, with AppKit retaining only panel placement, dragging and lifecycle ownership.
- **Windows (`src/windows/`)**:
  - Main thread calls `OleInitialize(None)` before creating windows and `OleUninitialize()` after `cef::shutdown()`.
  - Host creates top-level Win32 `HWND` (`WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN`) with a custom `WndProc` handling `WM_SIZE` (resizing embedded `AppView::hwnd()`), `WM_ACTIVATE`, `WM_CLOSE`, `WM_DESTROY`, `WM_HOTKEY` / keyboard accelerators, and single-instance wake messages.
  - `"dweb.cef_view"` `NativeComponent` creates a child container `HWND` (`WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS`), returns it from `NativeComponent::window()`, and resizes the active CEF child `HWND` inside `NativeComponent::window_placed(&mut self, at: Option<WindowPlacement>)`.
  - `src/windows/taskbar.rs` replaces its CEF Views `BarWindow` with a topmost `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST` Win32 window embedding an NSH `AppView` (pure-Rust taskbar strip) while matching the macOS vertical dock geometry (`64pt` width with `23pt` grip, `51pt` rows and `52pt` footer), non-activating focus behavior, and programmatic click hooks for acceptance tests.

## Thread Safety & Re-entrancy Rules
- `HostChannel::handle` callbacks run on NSH's engine thread. Every handler immediately posts an `Action` to the main/CEF UI thread (`post_task(ThreadId::UI, ...)`), never touching `Shell`, `NSWindow`, `HWND`, or CEF APIs directly from the engine thread.
- Host -> UI updates are debounced/diffed into immutable `ChromeSnapshot` values sent via `HostChannel::send("chrome.state", json)`.
- `Shell` never holds a `RefCell` borrow across CEF, AppKit, Win32, or `AppView` calls.

## Trade-offs & Risks
- **Async NSH layout vs synchronous acceptance assertions**: Because NSH runs layout on its engine thread and commits asynchronously to the main thread, host chrome state (`ChromeModel` in `src/ui/model.rs`) is maintained deterministically on the host side as the single source of truth for tab windowing, rebuild counting, and bounds computation, while NSH renders that exact state and reports user edits/clicks/layout bounds back. Acceptance helpers can inspect both host chrome model and live native/NSH geometry without flaky race conditions.
- **Multiple profiles in one container view**: With child browsers attached directly to a container `NSView` / `HWND`, switching profiles hides inactive child views (`setHidden(true)` / `SW_HIDE`) and shows the active child view without Chromium Views Widget profile restrictions. We will verify `smoke-macos.py --profiles` and `test-windows-macos.py` thoroughly to confirm zero cross-profile leaks or focus glitches.
