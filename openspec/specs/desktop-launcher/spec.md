# desktop-launcher Specification

## Purpose

Provide an application desktop with a local launcher and running taskbar.

## Requirements

### Requirement: Launch the application desktop

The host SHALL start ordinary interactive sessions on Desk and keep explicit web URL entry points usable.

#### Scenario: Start the desktop

- **WHEN** the user starts the product without a URL
- **THEN** the desktop displays the browser, install manager and verified applications available in this profile

#### Scenario: Find an application

- **WHEN** the user searches by name or module ID
- **THEN** only matching application icons remain in the launcher and the query stays local

### Requirement: Switch running applications

The taskbar SHALL reflect actual running applications and follow changes in the catalogue.

#### Scenario: Restore a window

- **WHEN** a user launches an already running application from Desk
- **THEN** its existing window returns to the foreground with its original document intact

#### Scenario: Update the application list

- **WHEN** the user completes installation or removal in the manager
- **THEN** the desktop updates its application icons without restarting the host

#### Scenario: Close an application

- **WHEN** a user closes one application window
- **THEN** its running indication disappears and other application windows remain usable
