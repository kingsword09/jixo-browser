## ADDED Requirements

### Requirement: Switch applications above Desk

The macOS desktop SHALL provide an independent native taskbar when Desk and an application are open on the ordinary desktop.

#### Scenario: Open Desk with no running applications

- **WHEN** Desk is the only open window
- **THEN** the launcher presents each application once in the searchable grid and reserves no space for a bottom Dock

#### Scenario: Launch an application from the grid

- **WHEN** the user opens an application from Desk
- **THEN** a single native panel provides running application controls and Desk has no duplicate web taskbar

#### Scenario: Switch without opening Desk

- **WHEN** a user chooses a running application on the floating bar
- **THEN** the original surface comes forward and keeps its document and keyboard focus

#### Scenario: Move the panel

- **WHEN** the user finishes dragging the floating taskbar
- **THEN** it settles inside the work area on the nearer edge and suppresses optional movement animation when reduced motion is requested

#### Scenario: Enter a fullscreen Space

- **WHEN** an application enters fullscreen
- **THEN** the floating taskbar stays out of the fullscreen content and returns when the application exits fullscreen

### Requirement: Temporarily show the desktop

A taskbar desktop command SHALL hide eligible windows and offer restoration of the same live workspace.

#### Scenario: Restore earlier windows

- **WHEN** the user invokes show desktop and then restores the workspace
- **THEN** the original visible applications return with their documents intact, and previously minimized or since closed applications stay out of the restored set

#### Scenario: Close Desk while showing the desktop

- **WHEN** the user closes Desk while its taskbar has temporarily hidden windows
- **THEN** the surviving hidden windows return and the taskbar closes

### Requirement: Transparent application titlebars

Every native CEF surface SHALL draw its content through a transparent AppKit
titlebar. A Browser, JMM or PLAOC surface SHALL expose its application icon as
an accessible titlebar settings button.

#### Scenario: Open application settings

- **WHEN** the user clicks the application icon in an application's titlebar
- **THEN** the host opens settings for that application and keeps the module
  identity bound to the originating native window
