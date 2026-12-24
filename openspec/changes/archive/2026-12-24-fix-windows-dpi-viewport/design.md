# Design

## Context

NSH reports native component placement in physical pixels and includes the owning window's physical pixels-per-point scale. The shared chrome model and CEF creation bounds use logical points. The Windows host reads the top-level client rectangle in native pixels, converts it to logical points for chrome sizing, and resizes the CEF child HWND with the container's native client rectangle.

The CEF GUI bootstrap executable has no DPI declaration in its embedded manifest. The Rust host's first `SetProcessDpiAwarenessContext` call returns `ERROR_ACCESS_DENIED`, and the trace reports Per-Monitor V1 awareness while NSH and CEF placement dimensions diverge on the 125% session. The mismatch is invisible at 96 DPI.

## Decisions

### 1. Set Per-Monitor V2 awareness in the packaged executable manifest

The Windows packager extracts the official CEF bootstrap manifest, adds `dpiAware=true/pm` and `dpiAwareness=PerMonitorV2,PerMonitor`, then applies the merged manifest to the renamed bootstrap executable. Windows establishes the context from that declaration before bootstrap or CEF code runs. The Rust entry point also requests the process context before either CEF `execute_process` dispatch, then sets the current UI thread to Per-Monitor V2. On Windows IoT Enterprise LTSC 2024, live testing shows the process context remains Per-Monitor V1 despite a valid embedded V2 manifest. `SetThreadDpiAwarenessContext` succeeds on that host and makes the current thread Per-Monitor V2. NSH and CEF top-level/native windows are created on this UI thread.

### 2. Use one physical-to-logical conversion boundary

`HostWindow::client_size` and the CEF container's `GetClientRect` remain physical-pixel reads. `Surface::content_size` converts the top-level client size with the scale most recently reported by NSH, falling back to `GetDpiForWindow` before the first placement. CEF child HWND placement stays in physical pixels and does not receive a second conversion.

### 3. Make the trace identify unit mismatches

The opt-in trace records the process and UI-thread DPI requests, both effective awareness contexts, and each sampled viewport placement with the NSH scale, top-level client size, container client size, and CEF child size. The Windows acceptance script enables tracing for its isolated run and preserves the profile and logs on failure. It does not record page content or additional URL data.

### 4. Keep tests platform-independent

The conversion helper remains in the shared UI model and receives deterministic tests for ordinary, fractional, and invalid scales. Live cross-monitor DPI transitions remain dependent on a Windows host with monitors at different scales.

### 5. Record the native window state around snap acceptance

The Windows acceptance driver has reached the Win+Left snap step after confirming the viewport, titlebar drag, and resize geometry on the current 125% display. The driver requested NSH activation and injected the chord in the same UI turn, even though the activation is asynchronous. It now waits for the target NSH HWND, or one of its child HWNDs, to become the foreground root before sending Win+Left. If activation does not complete within two seconds, acceptance fails with the foreground and target HWND evidence. Around the chord, the driver records visibility, minimized/maximized state, raw `GetWindowRect`, native styles, monitor work area, and NSH/CEF surface geometry.

The first instrumented interactive rerun confirmed that the target was foreground and `SendInput` accepted all four chord events. Windows placed the initially narrow ALPHA window at the left half of the 125% display work area. Its physical width increased from 1141 to 1456 pixels because the starting width was smaller than the snapped half-width. The old assertion required the width to decrease by at least 15%, so it rejected the correct left-half placement. Acceptance now compares the native rectangle against the nearest monitor's left-half work-area bounds, with tolerance for the invisible resize frame. Unit tests cover the expected half, an unsnapped narrow rectangle, the right half, and a vertically incomplete rectangle. A full interactive rerun passed the corrected snap check and the remaining Windows acceptance suite. It also confirmed `WindowPlacement.scale = 1.25`. This is test-only validation and does not alter normal window behavior or GPU configuration.

## Failure handling

If Windows rejects the explicit DPI-awareness call, startup continues and the trace records its return value and error code. The host reports the active NSH placement scale separately so a packaged-host failure can be diagnosed without claiming a live DPI result.

If native snap acceptance times out, its retained evidence must distinguish a foreground/input-target mismatch from a window-manager or viewport-geometry failure before any product behavior is changed. A width increase counts as success when the final native rectangle matches the left half of the monitor work area.
