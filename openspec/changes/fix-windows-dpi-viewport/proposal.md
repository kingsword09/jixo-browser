# Proposal

## Why

The renamed Windows package uses NSH logical points for shell layout and Win32 physical pixels for native CEF child windows. The host currently relies on the executable manifest to establish per-monitor DPI awareness, then derives shell sizes from APIs whose coordinate units depend on that process state. At a non-100% scale this can leave the CEF child HWND and the NSH viewport using different units, so the browser is clipped or the browser chrome is positioned at the wrong size.

## What Changes

- Establish per-monitor DPI awareness before creating the Windows message-pump window, NSH surfaces, or CEF browser windows.
- Keep the NSH placement scale as the single conversion factor from physical client pixels to logical shell points.
- Record the Windows DPI awareness, placement scale, native container size, and CEF child size in the opt-in startup trace.
- Add deterministic coverage for the physical-to-logical viewport conversion at 100%, 125%, 150%, invalid, and fractional scales.

## Capabilities

### Modified Capabilities

- `desktop-startup-diagnostics`: Windows startup evidence includes the DPI and viewport units used to place the native CEF child.

## Impact

- `src/windows.rs` and `src/windows/shell/windows.rs` gain Windows DPI initialization and placement diagnostics.
- `src/ui/model.rs` gains deterministic conversion coverage.
- The Windows package and rename behavior remain unchanged. This change fixes the host coordinate contract used by the renamed package.
