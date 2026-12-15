## 1. Native motion and layout

- [x] 1.1 Use AppKit window ordering behavior, handle interruptions and respect motion preferences.
- [x] 1.2 Eliminate unrelated work on movement and avoid rebuilding unchanged controls while resizing.
- [x] 1.3 Polish desktop icon and taskbar transitions with an accessible fallback.

## 2. Verification

- [x] 2.1 Compare foreground resize frame intervals on the same Intel Mac.
- [x] 2.2 Verify rapid reversals, reduced motion, window isolation, drag and retained documents.
- [x] 2.3 Run signed application regressions and publish the limits of the measurements.
