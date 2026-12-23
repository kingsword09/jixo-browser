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

## Failure handling

If Windows rejects the explicit DPI-awareness call, startup continues and the trace records its return value and error code. The host reports the active NSH placement scale separately so a packaged-host failure can be diagnosed without claiming a live DPI result.
