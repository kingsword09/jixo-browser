## ADDED Requirements

### Requirement: Use NSH for Windows titlebar behavior

Each desktop surface SHALL be an NSH-managed desktop window. The Windows shell SHALL use NSH's hidden-titlebar window attributes and titlebar component to hide the standard caption area while preserving a discoverable native drag region, resize borders, system window operations, and correct content bounds at the current DPI. The project SHALL not duplicate NSH's Windows non-client hit-testing or caption-button implementation in the surface host.

#### Scenario: Manipulate a window with the NSH title area hidden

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

### Requirement: Keep surface window ownership in NSH

The Windows host SHALL open each Browser, JMM, Desk, and installed application surface as an NSH-managed desktop window under the NSH engine host. The registered CEF native component SHALL be the only child HWND hosted inside the NSH viewport. The NSH Window SHALL disable automatic close-on-press and report close requests to the host so the existing CEF close lifecycle can approve or defer closing the owning surface.

#### Scenario: Apply hidden titlebar behavior through NSH

- **WHEN** a surface opens or its titlebar/fullscreen/DPI state changes
- **THEN** NSH SHALL be the component that applies non-client layout, drag hit testing, caption buttons, resize borders, snap behavior, and restore geometry
- **AND** the project host SHALL only synchronize CEF placement and surface lifecycle

#### Scenario: Preserve CEF close ownership

- **WHEN** the user presses the NSH-managed native close button
- **THEN** NSH SHALL report a close request for that surface without destroying the window automatically
- **AND** the host SHALL close the surface only after the existing CEF close lifecycle approves it
