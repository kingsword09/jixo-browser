## ADDED Requirements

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
