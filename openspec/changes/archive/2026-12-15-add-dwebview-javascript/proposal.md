## Why

The KMP desktop DWebView installs scripts before document code and awaits JavaScript expressions. Ordinary address navigation and browser feature probes do not implement that host API.

## What Changes

- Provide a Rust interface for main-document initialization and asynchronous expressions, including errors.
- Keep requests scoped to their browser and deliver a single response or cancellation.
- Verify execution against the actual renderer, including concurrent requests and subsequent navigations.

## Capabilities

### New Capabilities

- `dwebview-javascript` covers document-start installation and asynchronous expression results.

## Impact

Uses the CEF browser host's in-process protocol interface. No remote debugging server, external port, arbitrary script CLI or web-exposed native control is added.
