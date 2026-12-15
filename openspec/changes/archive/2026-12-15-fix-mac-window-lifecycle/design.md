## Decisions

Implement the macOS window delegate booleans explicitly. The CEF C++ interface returns true for framed window controls and resizing. Its generated Rust trait defaults to zero. Closing an individual tab should hide its view, activate the next tab, and detach the old view in a later UI task after the compositor has had time to stop using its overlay. The remaining views continue to belong to the window, so immediate shutdown can release all children without waiting on a timer.

## Intel Mac verification on 2026-12-15

All four 32-stage runs verified standard window styles and resized the real window to 520 × 480 and back to 1100 × 740. The 60-point strip tracked the content width, and each run shut down with two tabs open. The previous GPU overlay mailbox errors were absent in these runs. One run logged two non-fatal macOS task policy diagnostics at shutdown. Formatting, Clippy, all-target checks, ten unit tests, packaging and the separate sandbox smoke test passed.
