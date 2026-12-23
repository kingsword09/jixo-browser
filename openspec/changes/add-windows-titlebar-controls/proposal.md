# Proposal

## Why

After restoring Windows first-page rendering, the Windows host still creates a hand-owned WS_OVERLAPPEDWINDOW, so NSH is embedded as a child view and cannot apply its desktop window contract. macOS already uses a transparent full-size titlebar and an application-icon settings accessory. Windows needs the same surface-owned chrome through NSH's desktop window API.

Nex demonstrates the intended pattern. Its desktop root declares a hidden title bar, uses the NSH TitleBar component for the drag region, and marks custom controls with desktop.windowControl when the app owns those buttons. NSH 0.10.1 already implements the Windows WM_NCCALCSIZE, WM_NCHITTEST, resize border, caption button, snap, DPI, and fullscreen behavior. Jixo must use that implementation instead of duplicating those rules in src/windows/.

## What Changes

- Make each Browser, JMM, Desk, and installed application surface an NSH-managed desktop window. Keep an NSH AppView as the hidden engine host and let its shared Rust desktop-window root open the visible surface with window().
- Configure a 40-point hidden NSH title bar with NSH-owned Windows caption controls. If a future product decision chooses app-drawn caption buttons, use Nex's TitleBarControls::App pattern with desktop.windowControl views and frame: none. Do not add a second Win32 hit-test implementation.
- Render an accessible application-icon button inside the shared NSH TitleBar for Browser, JMM, and installed application windows. The button dispatches the existing typed app-settings command with the owning surface_key.
- Keep the CEF browser as a registered NSH NativeComponent below the titlebar and keep titlebar controls outside its child-HWND airspace. NSH owns window hit testing, keyboard operation, DPI, maximize/minimize, snap, and fullscreen state. The host only bridges lifecycle, CEF placement, and typed commands.
- Preserve macOS behaviour and add Windows native-pointer, keyboard, resize, DPI, and fullscreen acceptance before enabling the new mode by default.

## Capabilities

### New Capabilities
- `windows-titlebar-controls`: NSH-managed Windows titlebar presentation and app-icon settings control.

### Modified Capabilities

## Impact

Windows native surface integration, shared NSH shell model/root, and Windows live acceptance. This is a follow-up proposal; the startup-rendering correction is delivered independently. The migration removes the custom Windows top-level titlebar/fullscreen path rather than adding another parallel implementation.
