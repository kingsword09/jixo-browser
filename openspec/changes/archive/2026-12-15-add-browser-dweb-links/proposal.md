## Why

The upstream web.browser.dweb module accepts search and openinbrowser requests. The Rust shell currently rejects the DWeb scheme, so these browser entry points cannot open a page.

## What Changes

- Resolve both DWeb links and the corresponding web.browser.dweb GET addresses through a typed Rust browser request.
- Support address-bar and initial links, allow user-initiated main-frame DWeb links, and preserve the originating session.
- Validate navigation and history with an Intel Mac loopback fixture.

## Capabilities

### New Capabilities

- `browser-dweb-links` handles browser-specific DWeb link dispatch.

## Impact

Adds browser routing and AppKit system-browser handoff. This does not register a macOS-wide URL handler or claim the rest of the DWeb module registry.
