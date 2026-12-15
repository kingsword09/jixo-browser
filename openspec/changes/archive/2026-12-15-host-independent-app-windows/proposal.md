## Why

DWeb Browser is an application in a desktop that also hosts the installation manager and installed frontends. A single browser tab strip cannot provide simultaneous application windows.

## What Changes

- Give each verified app and the ordinary installation manager a separate native CEF window.
- Keep browser tabs, application popups, session storage and focus scoped to their own window.
- Support native dragging, resizing, minimization, restoration, fullscreen and independent close.

## Capabilities

### New Capabilities

- `desktop-windows` covers the native macOS application window lifecycle.

## Impact

Applies to the Intel macOS CEF host, shortcuts and acceptance tests. The desktop launcher follows as a separate change.
