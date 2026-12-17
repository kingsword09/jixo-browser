## Purpose

Provide a crash-safe, offline-first store for installed PLAOC applications,
their immutable revisions and verified web assets. The store keeps the current
package format as an import boundary and exposes no database or host path to a
renderer.

## ADDED Requirements

### Requirement: Keep an immutable revision history

The store SHALL represent each accepted application package as an immutable
revision identified by application ID, package digest and revision identity.

#### Scenario: Install a package

- **WHEN** a valid package is staged and verified
- **THEN** the store SHALL create a ready revision and expose its metadata only
  after all manifest, signature, package and asset checks pass

#### Scenario: Reject a changed source

- **WHEN** the source metadata or archive changes after review
- **THEN** the store SHALL reject activation and SHALL leave the active revision
  unchanged

### Requirement: Activate updates atomically

The store SHALL change the active revision pointer in one SQLite transaction
that checks the caller's expected active revision.

#### Scenario: Update succeeds

- **WHEN** a newer verified revision is activated with the current expected
  revision
- **THEN** readers SHALL observe either the old complete revision or the new
  complete revision and never a partial update

#### Scenario: Writer loses a race

- **WHEN** another writer changes the active revision before commit
- **THEN** the store SHALL return a conflict and SHALL not replace the newer
  active revision

### Requirement: Preserve rollback and crash recovery

The store SHALL retain the previous active revision according to policy and
recover unfinished transactions without selecting incomplete content.

#### Scenario: Process exits during activation

- **WHEN** the browser exits at any staging or commit boundary
- **THEN** the next launch SHALL recover the store and select the last complete
  active revision or the fully committed new revision

#### Scenario: Roll back an installed application

- **WHEN** the user selects a retained verified revision
- **THEN** the store SHALL activate that revision atomically and keep its digest
  and metadata unchanged

### Requirement: Serve verified assets through the store

The application resource handler SHALL resolve assets through the store API and
SHALL support bounded reads and byte ranges without exposing a database,
staging or host filesystem path.

#### Scenario: Read an asset

- **WHEN** an application document requests a valid path from its active origin
- **THEN** the handler SHALL return the verified MIME type and requested bytes

#### Scenario: Request a forbidden path

- **WHEN** a document requests traversal, a server file, an unknown origin or
  an invalid range
- **THEN** the handler SHALL reject the request without reading another app's
  content

### Requirement: Migrate the current catalogue

The store SHALL migrate the current `applications(id, revision, metadata,
archive)` database without requiring the original package files.

#### Scenario: Migrate valid rows

- **WHEN** the current schema contains a valid metadata and archive row
- **THEN** the store SHALL create an immutable revision and preserve its active
  application identity and package digest

#### Scenario: Migrate an invalid row

- **WHEN** a legacy row fails manifest, digest or ZIP validation
- **THEN** the store SHALL quarantine it with a reason and SHALL keep valid
  applications available

### Requirement: Support backup and portable export

The store SHALL provide a consistent backup and a versioned export containing
the metadata, revisions, chunks and integrity digests needed for restore.

#### Scenario: Restore a backup

- **WHEN** a backup passes schema and digest validation
- **THEN** the restored store SHALL expose the same active revision digests

#### Scenario: Export while the browser is running

- **WHEN** an export is requested with active readers
- **THEN** the export SHALL use a consistent snapshot and SHALL not expose a
  partially written archive

### Requirement: Keep remote distribution behind a repository API

The store MAY synchronize signed manifests and content-addressed chunks from a
remote repository, but a renderer SHALL never receive database credentials or
execute SQL remotely.

#### Scenario: Download a remote revision

- **WHEN** a signed manifest and all referenced chunks pass local verification
- **THEN** the store SHALL be able to activate the revision using the same local
  transaction as an imported package

#### Scenario: Remote transfer is interrupted

- **WHEN** a chunk download or repository request is interrupted
- **THEN** the store SHALL resume or discard staging without changing the active
  revision

### Requirement: Enforce quotas and lifecycle cleanup

The store SHALL enforce per-application and global limits before activation and
SHALL reclaim only chunks no longer reachable from active or retained revisions.

#### Scenario: Package exceeds a quota

- **WHEN** compressed or expanded package size exceeds policy
- **THEN** staging SHALL fail before activation and existing applications SHALL
  remain runnable

#### Scenario: Collect old content

- **WHEN** retention has expired and no reader references a revision
- **THEN** garbage collection MAY remove its unreferenced chunks without
  changing active or retained revisions
