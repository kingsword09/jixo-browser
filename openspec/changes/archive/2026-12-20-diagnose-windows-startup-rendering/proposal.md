# Proposal

## Why

The packaged Windows NSH host opens a white Desk window while macOS renders correctly. Existing CEF logs show bootstrap restart code 38 but do not distinguish an unpumped UI task, failed local resource load, renderer failure, or a native viewport placement problem. The Windows acceptance suite times out before producing its first driver event.

## What Changes

- Add opt-in, structured startup diagnostics for CEF initialization, UI task and pump dispatch, local resource responses, load failures, renderer termination, and Windows NSH viewport placement and paint dispatch.
- Keep diagnostics in the selected profile directory and redact sensitive URL components; do not enable debugging ports or record page bodies.
- Reproduce with the pinned Windows package, compare the working macOS event-loop integration, and fix the Windows startup defect supported by trace evidence.
- Document reproduction, the root cause, and verification results.
- Complete Windows regression gates by ignoring stale taskbar hit-test reports after resize/fold and compiling macOS-only bridge helpers only on macOS.

## Capabilities

### New Capabilities
- `desktop-startup-diagnostics`: Opt-in evidence for desktop browser startup and first-page rendering.

### Modified Capabilities

## Impact

Shared CEF diagnostics and resource adapter, Windows startup and native surface integration, a macOS trace initialization hook, Windows diagnostic/acceptance scripts, and troubleshooting documentation. No changes to DWeb origins, profile isolation, CEF archive pins, or UI/core engine contracts.
