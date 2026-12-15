## Why

The compatibility report describes loopback web pages. An installed frontend runs with a separate request context, virtual HTTPS host and response policies. It needs its own functional, HTML5test and GPU evidence.

## What Changes

- Reuse the functional, offline HTML5test and WebGPU workloads in a packaged www tree.
- Exercise real top-level application pages and read results back through the existing acceptance bridge.
- Preserve raw evidence for previews and installed packages, including skipped server-only cases and failure details.

## Capabilities

### Modified Capabilities

- `web-engine-acceptance` also measures an application origin.

## Impact

Disposable test packages and documentation only. No new browser switches or extra application privileges.
