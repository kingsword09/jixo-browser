## Why

Issue #1 calls for the third IPC stage, a bounded native shared-memory Ring Buffer evaluated against the existing BlobRef path.

## What Changes

- Add a portable single-producer, single-consumer ring with generation, sequence, bounded slots and close recovery.
- Add a permission-gated native CEF shared mapping transport and runtime capability negotiation.
- Exercise the same production adapter with the installed Windows Rex desktop and macOS CEF. Enable it only after sandbox and lifetime acceptance.

## Impact

Shared Rust IPC, desktop CEF adapters, macOS and Windows packaging and two-app acceptance. The page-facing MessagePort and BlobRef fallback remain available.
