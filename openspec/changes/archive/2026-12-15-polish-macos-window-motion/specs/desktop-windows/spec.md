## ADDED Requirements

### Requirement: Native window transition behavior

The macOS host SHALL keep native window motion under AppKit control, respect Reduce Motion and keep each surface's pending state independent.

#### Scenario: Restore during minimization

- **WHEN** the user reactivates a window before a delayed minimize check finishes
- **THEN** that check cannot hide the restored window or a later instance of the same application

#### Scenario: Reverse a fullscreen transition

- **WHEN** a second toggle arrives before the first native transition finishes
- **THEN** the window reaches the last requested state without overlapping fullscreen transitions

#### Scenario: Reduce motion

- **WHEN** the user prefers reduced motion
- **THEN** optional ordering and desktop icon animations are suppressed and native controls remain usable

### Requirement: Localize interactive resizing

Moving an application SHALL cause no browser tab strip rebuild. Repeated width notifications SHALL reuse the visible controls when possible.

#### Scenario: Resize the browser with multiple tabs

- **WHEN** the user changes the width without changing the visible tab range
- **THEN** existing controls resize without repeatedly querying bookmark storage or rebuilding the strip
