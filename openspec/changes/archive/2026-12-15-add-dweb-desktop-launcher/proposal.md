## Why

In the reference project the browser and install manager are applications launched by Desk. Users need a home surface and a way to switch back to running applications without losing their work.

## What Changes

- Start the ordinary GUI on Desk and preserve explicit browser URL launches and isolated tests.
- List browser, installer and applications verified for the current catalogue. Provide local search and a taskbar that follows the actual running windows.
- Reuse each existing window, including a minimized one. Refresh the desktop after catalogue changes.

## Capabilities

### New Capabilities

- `desktop-launcher` covers application discovery, activation and the running taskbar.

## Impact

Adds the Desk service, local assets, native navigation and Intel macOS acceptance scenarios. No new remote APIs or app privileges.
