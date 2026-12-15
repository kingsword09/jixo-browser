## ADDED Requirements

### Requirement: Verify titlebar dragging with native input

The Intel macOS acceptance harness SHALL check actual titlebar movement while multiple independent applications are open.

#### Scenario: Drag the active window

- **WHEN** the foreground notes fixture is dragged by its native titlebar
- **THEN** the same window moves without resizing, the other windows keep their frames and the unsaved document survives
