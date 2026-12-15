## Design

Let AppKit and WindowServer own the timing of native window ordering and fullscreen. Keep window size and focus stable while transitioning. Use per-window, cancelable state for deferred handling on Stage Manager. Query the accessibility preference at the time of the action. Do not create another rendering surface for an animation.

Bounds callbacks must not touch unrelated windows. A pure move requires no browser work. On browser width changes, coalesce redundant requests and resize existing controls in place. Rebuild the visible subset only when it changes. Avoid repeated SQLite reads during a live resize. The local desktop uses compositor-friendly transitions with a reduced-motion path.

## Verification

Run an identical changing-width workload against the pre-change and revised signed host. Measure requestAnimationFrame intervals and observed resize events in the foreground browser, separate from window server animation. Check native drag, minimize, immediate restore, fullscreen reversal, reduced motion and shutdown. Do not alter user preferences for testing.

## Intel Mac verification

- The signed host passed 41 Rust tests, formatting, strict Clippy, five sampler tests and 14 application workflows, including scoped titlebar input and both installer paths.
- The browser regained keyboard focus after a same-turn restore, a restore during minimization, and two fullscreen toggles. A later click or explicit activation takes precedence over reconciliation. Real titlebar dragging displaced Notes by 264 × 150 points without moving its siblings.
- Six alternating resize comparisons showed zero tab strip rebuilds on the revised host, a 32.9% reduction in median host CPU time, a 20.1% reduction for the family and approximately 59.98 foreground callbacks per second on both builds.
- Three paired fullscreen rounds used an AppKit-only control. Both had 16.669 ms median and 33.337 ms P95 WindowServer update intervals. The largest interval was 83.344 ms in the product and 50.006 ms in the control. The capture does not establish equality of perceived motion.
- See docs/macos-window-motion.md for raw data, the intermediate long frame, methods and limitations.
