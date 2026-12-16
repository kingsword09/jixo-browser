## Why

Desk can be covered by another application. Upstream TaskbarV2View.desktop.kt and TaskbarControllerBase.kt provide an independent application switcher and temporary access to the desktop.

## What Changes

- Replace the bottom web Dock with one floating, draggable AppKit taskbar for running apps. Keep the searchable Desk grid as the launcher.
- Provide a reversible show-desktop command which preserves window identity, drafts, and earlier minimizations.
- Use native animation and accessibility settings for edge snapping and visibility.
- Give every native application surface a transparent full-size titlebar. PLAOC
  surfaces expose their application icon as a titlebar settings button.

## Capabilities

### Modified Capabilities

- `desktop-launcher` gains an independent taskbar for live windows.

## Impact

Intel macOS host and local acceptance tools. No extra web view or renderer. Remove the internal Desk running-list callback. Persisted profiles and application APIs keep their existing format.
