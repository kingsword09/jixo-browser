# Design

## Decision

Place the macOS application-settings accessory at the trailing titlebar edge. Keep AppKit's close, minimize, and zoom controls system-owned and leave their frames, targets, and actions unchanged except for the existing minimize action forwarding.

Add a native acceptance predicate that checks traffic-light control frames are nonzero, square within one point, ordered from close to minimize to zoom, evenly spaced within two points, and vertically aligned within one point. Compare controls in window coordinates. Check that the attached settings accessory is on the trailing side, clear of the controls, and bound to its own window. Exercise the green button during the existing fullscreen sequence to preserve the transition count used by the performance sampler.

## Boundaries

- Preserve transparent titlebar content, fullscreen behavior, and native close, minimize, and zoom actions.
- Keep the application settings button accessible and bound to its owning window.
- Apply only to macOS titlebar placement. Windows titlebar behavior stays unchanged.

## Verification

- Assert traffic-light frame geometry and trailing accessory placement in the macOS live window acceptance.
- Run the macOS package and full native window acceptance.
- Run repository tests, Clippy, formatting, and strict OpenSpec validation.
