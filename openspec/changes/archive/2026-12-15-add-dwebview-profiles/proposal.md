## Why

DWebViewOptions.kt and DWebViewEngine.desktop.kt select a Chromium profile from the module ID, profile name and optional incognito session. Sharing a single browser context across all these cases would mix web data.

## What Changes

- Use the reference profile key format, preserving the existing default profile.
- Route named web views to separate CEF request contexts and give private sessions memory-only web storage.
- Keep in-memory browser library records separate from ordinary disk records. Inherit the active session on new tabs and popup windows.
- Provide an entry point for a private browser tab and an explicit return to the normal profile.

## Capabilities

### New Capabilities

- `dwebview-profiles` covers persistent module profiles and private session isolation.

## Impact

Affects browser creation, popup handling, internal pages, downloads, history, storage and the Intel Mac acceptance suite.
