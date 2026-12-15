# local-app-installations Specification

## Purpose

Manage persistent, profile-local copies of PLAOC frontend distributions.

## Requirements

### Requirement: Persist verified application versions

The browser SHALL install a verified copy under its application ID, require a newer version for replacement and keep the previous installation when verification or the transaction fails.

#### Scenario: Open without a source archive

- **WHEN** the original distribution has been deleted after installation and the same profile is launched again
- **THEN** the application is discoverable and can open its verified stored frontend with its own web storage

#### Scenario: Reject an invalid update

- **WHEN** a replacement has a mismatched hash, the same version or a lower version
- **THEN** the command fails and the previously installed version remains intact

### Requirement: Limit application visibility and removal

The host SHALL list, open, update and remove installed applications only in the chosen browser profile.

#### Scenario: Remove one application

- **WHEN** a user explicitly removes an installed ID
- **THEN** a new process cannot list or open that installation and all other installations remain available

#### Scenario: Stored content changes unexpectedly

- **WHEN** stored bytes fail checksum validation or a selected installation was replaced before loading
- **THEN** the host rejects the load without serving the changed content
