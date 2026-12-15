# jmm-app-manager Specification

## Purpose

Let a user inspect and open the installed local web applications visible to the current profile.

## Requirements

### Requirement: Show scoped installed applications

The built-in installation manager SHALL list stored applications, show details for a selected installation and expose a boolean isInstalled query for an exact application ID.

#### Scenario: Select an installed application

- **WHEN** a user opens the manager and selects an installed app
- **THEN** the detail page shows the app ID, version, archive size and digest, and its open action activates the application in its module profile

#### Scenario: Preview or private session

- **WHEN** a user inspects an uninstalled preview or opens the manager from a private session
- **THEN** no stored record from another context appears and isInstalled returns false for that application

#### Scenario: Unauthorized writes

- **WHEN** a page attempts to install, update or remove an app through the read-only resource handler
- **THEN** it receives an error and the catalogue remains unchanged

### Requirement: Manage local applications from the ordinary browser window

The host SHALL offer local package selection, review, explicit confirmation and cancellation in the active ordinary profile. It SHALL restrict writes to the reviewed content and installation revision.

#### Scenario: Confirm installation or upgrade

- **WHEN** the user selects a verified distribution and confirms its version in the manager
- **THEN** the new record becomes visible to the manager and name service in that browser process

#### Scenario: Cancel a review or replay an expired decision

- **WHEN** the user cancels or a page requests a decision that is no longer pending
- **THEN** no package is modified

#### Scenario: Remove an idle installed application

- **WHEN** the user confirms removal after closing that application's views
- **THEN** the package disappears from the active catalogue without changing other applications or their storage

#### Scenario: Untrusted navigation

- **WHEN** a request lacks an active ordinary manager view, a user gesture or the matching confirmation
- **THEN** the host refuses the management operation

### Requirement: Accept an actual macOS manifest selection

The Intel Mac browser SHALL review a local package selected in the system file dialog using the actual CEF selection callback.

#### Scenario: Select an application manifest in the native panel

- **WHEN** a user selects a valid manifest and confirms the native chooser
- **THEN** the host reviews that exact package and performs no installation until the separate review is confirmed

#### Scenario: Cancel selection

- **WHEN** a user dismisses the native panel without selecting a manifest
- **THEN** the catalogue remains unchanged and the user can reopen the chooser
