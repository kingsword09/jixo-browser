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
