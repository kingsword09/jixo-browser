## Why

The Rust delegate binding defaults omitted boolean methods to false, hiding native window controls. Rapid tab disposal also triggered intermittent GPU overlay errors in the packaged Intel build.

## What Changes

- Restore native close, minimize, zoom and resize behavior.
- Hide retiring browser views before releasing their resources and keep the replacement page visible.
- Verify window styles, a narrow layout, restoration and multi-tab shutdown on Intel macOS.

## Capabilities

### Modified Capabilities

- `browser-navigation` adds standard macOS window behavior.

## Impact

Changes the native window delegate, view removal order and local browser regression test.
