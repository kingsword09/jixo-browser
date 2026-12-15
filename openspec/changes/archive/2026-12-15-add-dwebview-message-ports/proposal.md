## Why

The KMP DWebView contract includes createMessageChannel, postMessage for strings and bytes, and transfer of additional message ports. A page-only MessageChannel test cannot demonstrate a Rust caller receiving data.

## What Changes

- Retain real browser MessageChannel objects for Rust callers, with document-specific handles.
- Support text, binary messages, transferred ports, ordered reads and explicit closure.
- Add a same-process Rust-to-renderer integration flow with a real page and a nested channel.

## Capabilities

### New Capabilities

- `dwebview-message-ports` provides bidirectional web messages and transferable browser ports.

## Impact

Extends the per-view JavaScript interface. No public IPC socket or globally accessible host dispatcher is added.
