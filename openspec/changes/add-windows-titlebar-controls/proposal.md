# Proposal

## Why

After restoring Windows first-page rendering, the Windows NSH host still shows the standard system caption. macOS already uses a transparent full-size titlebar and an application-icon settings accessory. Windows needs corresponding host-owned chrome with an explicit way to hide the system title area and an app-scoped icon button.

## What Changes

- Add a Windows host titlebar mode that hides the standard caption without losing move, resize, minimize, maximize/restore, close, or fullscreen behaviour.
- Present an accessible application-icon button for Browser, JMM, and installed application windows, bound to that surface's existing NSH app-settings action.
- Keep hit testing, native caption controls, DPI and fullscreen state in the platform host; keep icon identity and typed commands in the shared UI model.
- Preserve macOS behaviour and add Windows native-pointer, keyboard, resize, DPI, and fullscreen acceptance before enabling the new mode by default.

## Capabilities

### New Capabilities
- `windows-titlebar-controls`: Host-owned Windows titlebar presentation and app-icon settings control.

### Modified Capabilities

## Impact

Windows native surface integration, shared NSH shell model/root as needed, and Windows live acceptance. This is a follow-up proposal; the startup-rendering correction is delivered independently.
