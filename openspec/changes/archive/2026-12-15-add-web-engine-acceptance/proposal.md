## Why

The engine measurements obtained from sample applications cannot establish how the Rust product behaves. The CEF release bundle needs a repeatable compatibility run that can also be used for the planned WKWebView port once the CEF version is complete.

## What Changes

- Run local browser feature assertions, an offline HTML5test snapshot and WebGPU readback tests against the packaged executable.
- Preserve actual outputs, failures, missing APIs and version information for comparisons.
- Document the sequence and common workload for the second macOS engine.

## Capabilities

### New Capabilities

- `web-engine-acceptance` provides an engine-neutral set of product compatibility tests.

## Impact

Adds test fixtures and a loopback runner. No new production browser permissions, network services or runtime dependencies.
