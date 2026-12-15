## Why

The local www host currently responds with all bytes for every GET. A media player and data reader need host behavior for byte ranges on the actual application origin.

## What Changes

- Return single byte ranges and range headers for verified local assets.
- Handle unsatisfiable, conditional, multiple and malformed ranges explicitly.
- Verify exact response bodies, headers, media decoding and seeking inside real CEF application views.

## Capabilities

### Modified Capabilities

- `plaoc-web-bundles` adds range and HEAD semantics for the frontend asset server.

## Impact

Only verified public web assets can use these operations. The internal browser pages and private files keep their current policies.
