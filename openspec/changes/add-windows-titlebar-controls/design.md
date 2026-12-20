# Design

## Status

Planned after `diagnose-windows-startup-rendering`. Implementation and GUI acceptance are pending.

## Direction

Match the existing macOS full-size titlebar experience: remove the standard Windows caption text/background while retaining native window operations and a discoverable drag region. Evaluate native non-client handling and NSH custom chrome before choosing the implementation. Do not simply remove all frame styles: preserve resize borders, system menus, maximize work-area constraints, and fullscreen restore bounds.

Browser, JMM, and installed application windows receive an accessible app-icon button which dispatches the existing app-settings command to the owning surface, not the globally selected tab. Use bundled built-in SVGs and a safe fallback for installed apps. Manifest icon loading remains local-resource policy work and must not introduce unrestricted filesystem reads. Desk's titlebar remains draggable without an app-settings button, matching the existing macOS policy.

The NSH titlebar must have its own layout region outside the CEF child HWND so the CEF airspace cannot cover controls. Hit-test empty titlebar space for dragging and interactive icon/caption buttons as client controls. Define DPI-scaled geometry and restore non-client/layout state after minimize, maximize, and fullscreen.

## Verification

Add deterministic model tests for layout and action targeting. Extend live Windows acceptance with actual pointer presses on the icon, per-surface settings state, titlebar dragging, resize borders, maximize/restore/close and fullscreen transitions. Cross-check macOS without claiming GUI verification on Windows.
