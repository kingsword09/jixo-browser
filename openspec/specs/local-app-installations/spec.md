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

### Requirement: Store installed application assets as content-addressed revisions
The local application store SHALL persist immutable revisions and verified `usr/www` assets as deduplicated SHA-256-addressed chunks. A transaction SHALL activate a revision only after package, manifest, path, size and asset validation succeeds.

#### Scenario: Open an installed application
- **WHEN** a profile opens a valid installed application
- **THEN** the store SHALL expose its active revision and read only requested assets from that revision

#### Scenario: Deduplicate application assets
- **WHEN** two revisions contain an identical chunk
- **THEN** both revision indexes SHALL reference one immutable chunk record

#### Scenario: Read an application byte range
- **WHEN** an application resource request contains a valid byte range
- **THEN** the store SHALL load only chunks intersecting the requested range and return the existing range response contract

#### Scenario: Reject corrupted chunk data
- **WHEN** a requested chunk no longer matches its SHA-256 digest
- **THEN** the handler SHALL reject the resource without serving changed bytes

### Requirement: Activate and retain revisions atomically
The local application store SHALL insert a verified revision and switch its active pointer in one transaction that checks the expected revision. Updates and uninstall SHALL retain immutable revision data.

#### Scenario: Update succeeds
- **WHEN** a newer revision is activated with the current expected active revision
- **THEN** new catalogue reads SHALL select the new revision and existing readers SHALL retain their selected revision

#### Scenario: Writer loses a race
- **WHEN** another writer changes the active revision after review
- **THEN** activation SHALL fail without replacing the newer pointer

#### Scenario: Uninstall an application
- **WHEN** the active application is uninstalled
- **THEN** the catalogue SHALL hide it while its retained immutable revisions remain valid for active readers

### Requirement: Reject the legacy archive-BLOB schema
The local application store SHALL require the new content-addressed schema and SHALL not silently reinterpret the legacy archive-BLOB database.

#### Scenario: Open a legacy application database
- **WHEN** a profile contains only the old archive-BLOB schema
- **THEN** opening the store SHALL return a clear unsupported-schema error without modifying or deleting that database
