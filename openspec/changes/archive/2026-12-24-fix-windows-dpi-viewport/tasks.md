# Tasks

## 1. Specify the Windows coordinate contract

- [x] 1.1 Add the modified startup-diagnostics requirement for per-monitor DPI awareness and physical CEF child placement.
- [x] 1.2 Record the entry-point, conversion, trace, and live-host limitations in the design.

## 2. Fix the Windows host

- [x] 2.1 Establish per-monitor V2 DPI awareness before creating Windows HWNDs or initializing CEF.
- [x] 2.2 Record DPI initialization and native viewport geometry in the opt-in trace.
- [x] 2.3 Preserve one physical-to-logical conversion boundary for shell sizing and CEF placement.
- [x] 2.4 Keep native screen geometry comparisons in physical pixels across host and CEF HWNDs.
- [x] 2.5 Set process DPI awareness before either CEF process-dispatch call.
- [x] 2.6 Record the effective process DPI awareness.
- [x] 2.7 Add and validate Per-Monitor V2 awareness in the packaged bootstrap manifest.
- [x] 2.8 Set and verify the UI thread's Per-Monitor V2 context before window creation.
- [x] 2.9 Make the Windows acceptance script enable and retain its diagnostic trace.
- [x] 2.10 Trace the NativeComponent creation and placement lifecycle to locate the missing viewport callback.
- [x] 2.11 Record target/foreground HWNDs and physical window plus CEF viewport geometry around the failing native snap acceptance step.
- [x] 2.12 Wait for the target native window to become foreground before injecting Win+Left, and report the observed HWND state if activation fails.
- [x] 2.13 Judge Win+Left against the monitor's left-half work-area bounds so an initially narrow window may grow to its snapped width.

## 3. Validate

- [x] 3.1 Add deterministic conversion tests for 100%, 125%, 150%, fractional, and invalid scales.
- [x] 3.2 Run `cargo fmt --all --check`.
- [x] 3.3 Run `cargo test --locked`.
- [x] 3.4 Run `cargo clippy --locked --all-targets -- -D warnings`.
- [x] 3.5 Run `openspec validate fix-windows-dpi-viewport --strict` and `openspec validate --all --strict`.
- [x] 3.6 Rerun Windows packaging and acceptance from the repository's Windows checkout. Packaging and full GUI acceptance passed.
- [x] 3.7 Cross-check all Windows targets and Clippy with the pinned nightly using `--features cef/dox`, which skips the CEF native wrapper build that requires the Windows SDK.
- [x] 3.8 Inspect the retained native HWND and viewport evidence in interactive Windows acceptance.
- [x] 3.9 Add and run deterministic unit tests for the left-half work-area rectangle check. The Windows suite passed 92 tests.
- [x] 3.10 Rerun the full interactive Windows acceptance and confirm the left-half work-area check.
