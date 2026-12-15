## Why

The persisted frontend store needs a user-visible entry point and the JMM installation status API. A temporary preview should never appear as an installation.

## What Changes

- Expose jmm.browser.dweb through the browser menu, DWeb discovery and trusted module URLs.
- Render the profile's installed list and details with a direct open action.
- Implement a read-only isInstalled query and verify session boundaries in CEF.

## Capabilities

### New Capabilities

- `jmm-app-manager` covers local installation status, app details and opening an installed frontend.

## Impact

Adds one built-in module and two internal pages. The management CLI retains write operations. Network installers and page-initiated mutations remain unavailable.
