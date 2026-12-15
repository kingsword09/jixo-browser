## Why

DWeb routes are owned by modules. The desktop browser needs to discover real built-in modules and route requests by owner before adding the installed-app runtime.

## What Changes

- Add a Rust registry for the existing browser module and the DWeb name service.
- Provide query, category search, deep-link lookup and open operations based on the registered capabilities.
- Serve the read-only registry at the CEF HTTPS origin dns.std.dweb and expose a module list in browser chrome.

## Capabilities

### New Capabilities

- `dweb-module-discovery` covers built-in module lookup and dispatch.

## Impact

Connects the host entry points, CEF resource handlers, browser menu and isolated acceptance runner. No operating-system DNS or default browser settings are changed.
