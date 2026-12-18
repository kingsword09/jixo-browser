## ADDED Requirements

### Requirement: Provide a bounded Windows native taskbar

The Windows x64 host SHALL expose a topmost non-activating native taskbar for
running applications and SHALL keep its layout within the display work area.

#### Scenario: Open an application from Desk

- **WHEN** a verified application is opened from the Desk grid
- **THEN** one native application window appears and one taskbar entry represents it

#### Scenario: Switch without opening Desk

- **WHEN** a user chooses a visible taskbar application control
- **THEN** the original native surface returns to the foreground and keeps its document

#### Scenario: Multiple running applications

- **WHEN** five application windows are running
- **THEN** the taskbar remains bounded, keeps each application represented once, and exposes an overflow scroll view when necessary

### Requirement: Keep Desk free of a duplicate web taskbar

The Windows Desk renderer SHALL show the searchable application grid without a
second web-rendered running-application taskbar.

#### Scenario: Start Desk with no running applications

- **WHEN** the product starts on Desk
- **THEN** the grid occupies the launcher surface and no duplicate taskbar is rendered in the page
