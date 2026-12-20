## ADDED Requirements

### Requirement: Support a host-owned Windows titlebar

The Windows shell SHALL support hiding the standard system caption area while preserving a discoverable native drag region, resize borders, system window operations, and correct content bounds at the current DPI.

#### Scenario: Manipulate a window with the system title area hidden

- **WHEN** the user drags, resizes, minimizes, maximizes, restores, or closes a window in host-owned-titlebar mode
- **THEN** the corresponding native operation SHALL affect only that window and SHALL preserve the live CEF document until the window is closed

#### Scenario: Restore after fullscreen or a DPI change

- **WHEN** a window leaves fullscreen or moves to a display with different DPI
- **THEN** caption control geometry, drag hit testing, and the CEF viewport SHALL match the restored window without covering interactive chrome

### Requirement: Open settings from the owning application's icon

Browser, JMM, and installed application windows SHALL expose an accessible, keyboard-operable app-icon titlebar button which opens the owning surface's settings through the existing typed UI command.

#### Scenario: Open settings with another application active

- **WHEN** the user invokes an app-icon button belonging to a nonselected window
- **THEN** the settings SHALL identify and operate on that button's owning application and SHALL NOT target the previously active application

#### Scenario: Keep titlebar controls outside the CEF airspace

- **WHEN** CEF content renders, resizes, or takes keyboard focus
- **THEN** the icon and caption controls SHALL remain visible, operable, and outside the child-browser viewport
