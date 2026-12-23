# Design

## Approach

Enable diagnostics only with `FDE2E_STARTUP_TRACE=1`. Write JSON Lines under the selected profile with elapsed monotonic time, process/thread identity, event name, and structured metadata. Write each event before leaving a diagnostic checkpoint so GUI bootstrap stdout redirection is not required. Resource callbacks log only immutable response metadata, never UI state, request bodies, or document contents.

Capture initialization and shell creation boundaries, CEF UI task posting/execution, sampled message-pump scheduling/work, main-frame loads/errors, local resource factory/open/headers/completion events, Windows native component placement and CEF HWND geometry, and sampled NSH paint dispatch before/after `DispatchMessageW`. NSH paint dispatch is evidence of handler execution, not a claim that DXGI presented pixels.

Use the same shared CEF trace writer from both hosts so macOS can collect comparable resource events without changing its working run loop. Do not replace the Windows event loop or introduce a periodic pump until evidence establishes a scheduling defect. Preserve the CEF UI-thread boundary and release Rust borrows before callbacks which may re-enter CEF.

## Evidence-backed Windows correction

The fresh-profile trace confirmed that initialization, scheme registration, and native viewport creation succeeded but the first idle pump turn left no timer armed. Manual repeated pump dispatch released queued UI tasks. Unlike macOS, Windows had no independent heartbeat. The pinned CEF sample `tests/shared/browser/main_message_loop_external_pump.cc` also rearms its maximum-delay timer after an idle work turn. Windows now requests that timer through the existing shared scheduler after `end_work()` returns `Noop`, preserving earlier or immediate work and shutdown cancellation. The shared `end_work()` behaviour and the macOS heartbeat remain unchanged.

With this correction the packaged Windows trace reached `resource.module.request`, returned the Desk HTML/CSS/JavaScript/SVG assets with HTTP 200, and completed the main-frame load with HTTP 200. Live screen capture showed the Desk background and browser icon.

## Verification

The no-trace regression reached the final Desk toggle after taskbar fold/expand but clicked a stale footer position: the host height had changed before the asynchronous NSH footer report caught up. Accept hit-test reports only when their width, height, grip, and footer agree with the current viewport, and reject clipped rows. Cover the report-readiness rule with deterministic tests. Remove unused address-bridge fields and target-gate helper methods that are used only by the macOS host/acceptance so strict Windows Clippy passes without suppressing lints.

The existing acceptance driver also reposts its periodic task after each asynchronous script reply, accumulating polling chains, and mixes screen coordinates with a second DPI conversion. Keep one periodic poll chain; use `GetClientRect` relative to the page's actual CSS viewport and `ClientToScreen` on the CEF HWND for native input. A single OS pointer click must be sufficient; do not also send CEF synthetic mouse clicks into a windowed browser.

Repackage Windows with the pinned nightly and CEF archive, reproduce in a fresh temporary profile, inspect event order, and apply the smallest evidence-backed correction. Add a focused regression test for the demonstrated defect. Run all repository gates and the live Windows acceptance suite; report unavailable macOS SDK/runtime checks honestly. Retain unsuccessful diagnostic traces in temporary directories for inspection.
