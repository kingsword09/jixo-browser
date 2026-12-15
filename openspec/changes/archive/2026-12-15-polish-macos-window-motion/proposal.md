## Why

Every bounds notification currently queues a redraw across every native window. Dragging an unrelated application repeatedly rebuilds the browser controls, including database lookups. Stage Manager can also leave an outgoing window on screen while a deferred minimize request is pending.

## What Changes

- Use native AppKit ordering, minimization and fullscreen animation behavior, and respect Reduce Motion.
- Make rapid minimize, restore and fullscreen actions converge on the user's latest intent.
- Keep expensive tab and bookmark work out of native move and resize callbacks.
- Measure frame intervals during continuous viewport resizing and exercise interrupted transitions on the Intel Mac.

## Capabilities

### Modified Capabilities

- `desktop-windows` covers native transitions, motion accessibility and locality of layout work.

## Impact

Intel macOS Rust host, isolated motion tests and desktop presentation. The existing window and package acceptance flows remain required for this change.
