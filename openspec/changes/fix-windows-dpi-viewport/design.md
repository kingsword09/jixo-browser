# Design

## Context

NSH reports native component placement in physical pixels and includes the owning window's physical pixels-per-point scale. The shared chrome model and CEF creation bounds use logical points. The Windows host reads the top-level client rectangle in native pixels, converts it to logical points for chrome sizing, and resizes the CEF child HWND with the container's native client rectangle.

The host did not explicitly set process DPI awareness before creating its first Windows HWND. That leaves the result dependent on the bootstrap executable's manifest and allows Windows API virtualization to disagree with NSH's placement scale. The disagreement is invisible at 96 DPI and appears at 125% or 150% DPI.

## Decisions

### 1. Set per-monitor V2 awareness at the Windows entry point

Call `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` before `initialize_pump_window`, CEF initialization, or any `Surface::new` call. The call is process setup and does not change the existing NSH ownership model. The host continues to use its packaged CEF bootstrap on Windows.

### 2. Use one physical-to-logical conversion boundary

`HostWindow::client_size` and the CEF container's `GetClientRect` remain physical-pixel reads. `Surface::content_size` converts the top-level client size with the scale most recently reported by NSH, falling back to `GetDpiForWindow` before the first placement. CEF child HWND placement stays in physical pixels and does not receive a second conversion.

### 3. Make the trace identify unit mismatches

The opt-in trace records the process DPI initialization result and each sampled viewport placement with the NSH scale, top-level client size, container client size, and CEF child size. It does not record page content or additional URL data.

### 4. Keep tests platform-independent

The conversion helper remains in the shared UI model and receives deterministic tests for ordinary, fractional, and invalid scales. Live cross-monitor DPI transitions remain dependent on a Windows host with monitors at different scales.

## Failure handling

If Windows rejects the explicit DPI-awareness call, startup continues and the existing API fallback remains available. The trace records the return value so a packaged-host failure can be diagnosed without claiming a live DPI result.
