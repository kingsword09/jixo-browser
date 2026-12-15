## Why

The initial installed-app measurements in 86cfdfa showed that the host blocks even an application's own embedded HTML documents. The reference MultiWebViewController lets iframe requests follow web origin policy.

## What Changes

- Permit verified application documents to be embedded by their own origin.
- Keep unrelated origins and opaque ancestors blocked and keep internal browser and manager pages unframeable.
- Verify real child document messages, storage and CSP enforcement, then rerun application HTML5test and GPU checks.

## Capabilities

### Modified Capabilities

- `plaoc-web-bundles` supports same-origin child documents.

## Impact

Changes the framing policy for application assets. No change to asset lookup, context selection, object policy or browser chrome privileges.
