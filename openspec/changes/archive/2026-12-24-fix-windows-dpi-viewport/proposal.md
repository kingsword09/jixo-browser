# Proposal

## Why

The renamed Windows package uses NSH logical points for shell layout and Win32 physical pixels for native CEF child windows. The host currently relies on the executable manifest to establish per-monitor DPI awareness, then derives shell sizes from APIs whose coordinate units depend on that process state. At a non-100% scale this can leave the CEF child HWND and the NSH viewport using different units, so the browser is clipped or the browser chrome is positioned at the wrong size.

## What Changes

- Set Per-Monitor V2 DPI awareness in the packaged Windows bootstrap manifest and request it before CEF process dispatch.
- Set the Windows UI thread to Per-Monitor V2 before CEF/NSH create any HWNDs when the process default remains at Per-Monitor V1.
- Keep the NSH placement scale as the single conversion factor from physical client pixels to logical shell points.
- Record the Windows DPI awareness, placement scale, native container size, and CEF child size in the opt-in startup trace.
- Retain native HWND, foreground-window, state, and physical geometry evidence when Windows titlebar snap acceptance fails.
- Add deterministic coverage for the physical-to-logical viewport conversion at 100%, 125%, 150%, invalid, and fractional scales.

## Capabilities

### Modified Capabilities

- `desktop-startup-diagnostics`: Windows startup evidence includes the DPI and viewport units used to place the native CEF child.

## Impact

- `scripts/package-windows.ps1` updates the renamed bootstrap executable's manifest. `src/windows.rs` and `src/windows/shell/windows.rs` record the effective awareness and viewport placement. `src/windows/acceptance.rs` records native input and HWND state around snap verification so the remaining live acceptance failure can be distinguished from a geometry mismatch.
- `src/ui/model.rs` gains deterministic conversion coverage.
- The Windows package keeps the same output layout and CEF runtime. Its DPI manifest establishes the coordinate contract required by the renamed package.
