# desktop-windows Specification

## Purpose

Manage browser and installed applications in independent native windows.

## Requirements

### Requirement: Own independent application windows

The Rust host SHALL provide the browser, ordinary install manager and each running application with independent native surfaces, while grouping related web views within the owning application.

#### Scenario: Launch and refocus

- **WHEN** an application is launched again
- **THEN** the existing window is restored and brought forward with its document and storage intact

#### Scenario: Manipulate one application

- **WHEN** a user moves, resizes, minimizes, restores or toggles fullscreen on an app
- **THEN** its native window changes state independently and another application's document stays alive

#### Scenario: Close a window

- **WHEN** a user closes an application window
- **THEN** only its own views are closed and the remaining applications are still usable

### Requirement: Verify titlebar dragging with native input

The Intel macOS acceptance harness SHALL check actual titlebar movement while multiple independent applications are open.

#### Scenario: Drag the active window

- **WHEN** the foreground notes fixture is dragged by its native titlebar
- **THEN** the same window moves without resizing, the other windows keep their frames and the unsaved document survives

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
