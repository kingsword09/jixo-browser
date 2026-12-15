## Why

Setting bounds exercises the programmatic layout path. The requested user workflow also needs evidence that macOS accepts an actual titlebar drag while other applications remain open.

## What Changes

- Add a test-only macOS pointer exercise restricted to the foreground notes fixture.
- Check displacement and other window frames before the ordinary lifecycle test resumes.

## Capabilities

### Modified Capabilities

- `desktop-windows` adds a native input acceptance scenario.

## Impact

Applies to a separate optional test requiring an unlocked, visible desktop and event access. No helper is shipped in the application.
