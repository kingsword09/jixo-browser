## ADDED Requirements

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
