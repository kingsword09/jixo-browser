## Why

KMP MultiWebViewController checks top-level navigation and new windows. The Rust frontend currently lets an ordinary web link replace the application or inherit its module profile in a popup.

## What Changes

- Route interactive web links from the application into the user's ordinary browser session.
- Preserve the application and its data for internal links, and prevent unknown DWeb hosts from becoming public browser destinations.
- Test same-window links, popup targets, DWeb browser dispatch and rejection paths in both preview and installation flows.

## Capabilities

### Modified Capabilities

- `plaoc-web-bundles` specifies application navigation and profile boundaries.

## Impact

Applies to verified local application profiles. Ordinary and private tabs retain their existing behavior.
