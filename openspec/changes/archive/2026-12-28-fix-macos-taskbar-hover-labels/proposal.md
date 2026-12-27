## Why

macOS floating taskbar hover hints currently render as unframed text over the desktop. Application labels, drag instructions and the workspace action become detached from their controls and may overlap unrelated windows.

## What Changes

- Place taskbar hints beside the hovered control, inside the screen work area and away from the docked panel.
- Give each hint an opaque adaptive surface, readable text, padding, rounded corners, border and shadow.
- Keep the existing application selection, drag, fold, restore and show-desktop actions.

## Capabilities

### Modified Capabilities
- desktop-launcher

## Impact

`src/ui/taskbar.rs`, `src/mac/shell/taskbar.rs`, and macOS taskbar acceptance. No browser engine or Windows taskbar behavior changes.
