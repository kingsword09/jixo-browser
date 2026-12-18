## ADDED Requirements

### Requirement: Own independent Windows application windows

The Windows x64 host SHALL provide Desk, Browser, JMM and each running installed
application with independent native CEF surfaces while grouping related web views
inside the owning surface.

#### Scenario: Restore an existing application

- **WHEN** an already running application is launched again
- **THEN** its existing native window is restored and brought forward with its document intact

#### Scenario: Manipulate one application

- **WHEN** a user moves, resizes, minimizes, restores or toggles fullscreen on one application
- **THEN** only that native surface changes state and other application documents remain alive

#### Scenario: Close one application

- **WHEN** a user closes one application window
- **THEN** only its views and taskbar entry are removed and remaining applications stay usable

### Requirement: Prevent duplicate ordinary Windows launches

The Windows x64 host SHALL allow only one ordinary browser instance for the
named local mutex and SHALL activate the existing Desk window for repeated user
launches.

#### Scenario: Launch the product twice

- **WHEN** a second ordinary launch occurs while the first Desk is visible
- **THEN** no second Desk window is created and the existing instance is activated

### Requirement: Restore a temporary Windows workspace

The Windows taskbar SHALL hide eligible visible application windows as one
workspace and restore the same surviving set later.

#### Scenario: Show and restore the desktop

- **WHEN** a user invokes the Desk control and then invokes it again
- **THEN** the original visible application windows return with their documents intact

#### Scenario: Close Desk during workspace hiding

- **WHEN** Desk is closed while application windows are temporarily hidden
- **THEN** surviving hidden windows return and the taskbar is removed
