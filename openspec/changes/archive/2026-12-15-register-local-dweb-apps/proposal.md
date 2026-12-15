## Why

A local PLAOC frontend is currently reachable only during process startup. The DWeb name service needs to find and activate a verified application while keeping private windows separate.

## What Changes

- Index the mounted application in the calling profile's directory, query and application search.
- Route user-initiated open requests to a live web view or reopen it in the matching module context.
- Verify real rendered clicks and private-session behavior on Intel macOS.

## Capabilities

### Modified Capabilities

- `dweb-module-discovery` adds scoped lookup and activation of local applications.

## Impact

Changes Rust module resolution, CEF profile registration and the local package acceptance flow. No persistent installation is implied.
