## Why

Issue #1 needs a working channel between independent installed Dweb applications. Document MessagePort uses DevTools and Base64.

## What Changes

Implement the control and BlobRef stages of the IPC RFC. Require matching permissions and show grants during review. Preserve MessagePort and the CEF sandbox.

## New Capabilities

- plaoc-ipc

## Impact

Rust core, manager, desktop CEF renderer and browser, macOS helper packaging and tests. The RFC tracks later shared-memory and additional WebView runtime experiments.
