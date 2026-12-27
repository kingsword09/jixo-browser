# Use DWeb application icons in native titlebars

## Why

macOS titlebar settings buttons currently use generic SF Symbols and Windows titlebars use hard-coded browser and manager SVGs. Installed DWeb applications lose their declared manifest icons and fall back to a letter because the app manifest parser discards the icons field.

## What changes

- Preserve a safe, packaged icon candidate from each installed DWeb application's manifest and verified web bundle.
- Show the owning DWeb application's icon in its native titlebar settings button on macOS and Windows.
- Keep built-in Browser and JMM artwork, with a named application fallback when no valid packaged icon is available.
- Verify manifest selection, package path confinement, icon data propagation, and titlebar behavior with deterministic tests and desktop acceptance.

## Capabilities

### Modified capabilities
- desktop-launcher: native application titlebar settings buttons use each application's packaged icon.

## Impact

- src/bundle.rs, src/apps.rs, src/modules.rs, shared titlebar icon selection, macOS and Windows surface creation, and acceptance coverage.
