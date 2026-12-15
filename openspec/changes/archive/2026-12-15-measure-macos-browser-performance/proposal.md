## Why

A Mac engine comparison needs repeatable measurements of the Rust product with the renderer, GPU and utility processes included. The first measurements use the packaged CEF application.

## What Changes

- Exercise single-tab and multi-tab startup, a quiet interval, a script kernel and a visible animation.
- Measure CPU time and memory of the host and its associated processes, then measure the application, archive and fresh profile sizes.
- Retain raw run data, phase definitions, sample counts and hardware information for the subsequent WKWebView build.

## Capabilities

### New Capabilities

- `browser-performance` defines the macOS product workload and reporting contract.

## Impact

A local test mode opens a bounded set of loopback pages only in a fresh acceptance profile. The default browser startup remains unchanged.
