## Approach

Use the five-window benchmark checkpoint to allow an external Swift test helper to identify the exact test PID, bundle, focused notes window, titlebar hit and available permissions. Send a short drag away from window controls. Verify a changed origin for the same window with unchanged size and unchanged sibling frames, then resume the remaining lifecycle assertions. Keep this helper outside the application bundle and the performance measurements.

## Intel Mac evidence

Process-targeted mouse events alone produced zero movement. Native Quartz events after hit testing the titlebar did move the window. Very short drags showed partial travel near other window edges, so the final helper uses a 264 by 240 point gesture and requires substantial travel on both axes. Two consecutive full runs moved the notes fixture by (264, 220) and (253, 150) points. Window number, size, all four other window frames, retained draft, taskbar lifecycle and final clean exit passed. This helper uses system input during the opt-in test. Resizing still uses the native bounds API.
