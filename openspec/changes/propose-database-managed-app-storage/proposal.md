## Why

Upstream issue [BioforestChain/dweb_browser#230](https://github.com/BioforestChain/dweb_browser/issues/230)
proposes moving dweb app management from filesystem entries to a database. The
motivation is sound for Jixo Browser. Application installation needs a durable
revision history, crash-safe activation, import and export, and a management UI
that can query metadata without scanning arbitrary directories.

The current Rust application already takes an important first step. The
`local-apps.sqlite3` catalogue stores one metadata blob and one verified ZIP
blob per installed app. Installation and update use a SQLite transaction, and
the runtime reads the active archive from the database. The remaining design
still has filesystem-shaped boundaries. A user selects `metadata.json`, the ZIP
must be a neighbouring file, previews are filesystem-only, one large archive is
loaded and expanded in memory, and the schema has no immutable revision,
retention, migration, backup, or remote repository contract.

This change proposes the complete storage boundary for Jixo Browser. It keeps
SQLite as the local authoritative store, introduces an engine-neutral
`AppStore` service, and leaves PostgreSQL or another server database behind a
remote repository protocol. A desktop browser must continue to install and run
without a network service.

## What Changes

- Define a versioned application store with immutable application revisions and
  an explicit active revision pointer.
- Replace the current single-row archive shape with normalized metadata,
  content-addressed chunks, file indexes, signatures, install transactions and
  garbage-collection state.
- Keep the existing `metadata.json` plus ZIP format as an import boundary so
  existing PLAOC packages remain installable.
- Make install, update, rollback, uninstall and recovery crash-safe with one
  transaction for the active pointer and a resumable staging phase for bytes.
- Serve verified assets through the Rust scheme handler using the store API.
  The handler must never expose a database path, archive path or host path to a
  web document.
- Add migration from the current `applications(id, revision, metadata,
  archive)` table without requiring the original package files.
- Add database backup, restore, export and import contracts with checksums and
  schema versioning.
- Define an optional remote repository protocol. A future service may use
  PostgreSQL for metadata and object storage for chunks, but the desktop client
  must not connect directly to PostgreSQL.
- Add macOS x64 acceptance for migration, atomic update, rollback, backup,
  concurrent reads, range reads, quota enforcement and recovery after an
  interrupted write.

## Goals

- Preserve the current PLAOC manifest and origin semantics.
- Make a failed download or process crash leave the previously active revision
  runnable.
- Avoid loading an entire application archive when one asset is requested.
- Deduplicate identical chunks across revisions while retaining independent
  revision identities.
- Make the database portable enough for local backup and restore.
- Keep security checks at the store boundary instead of relying on the manager
  UI.
- Provide a path to remote distribution without treating a network database as
  a local filesystem.

## Non-goals

- Expose SQL, SQLite files, PostgreSQL credentials or object-store URLs to a
  PLAOC document.
- Make PostgreSQL a required desktop dependency.
- Claim that a database alone provides global distributed consistency. Remote
  sync needs signed manifests, conflict rules, resumable transfer and a server
  policy.
- Change the JavaScript application API in this proposal.
- Remove the ZIP package format before an import and rollback path is accepted.

## Options considered

### SQLite with archive BLOBs

This is close to the current implementation and has a small operational
footprint. It gives atomic transactions and simple backups. A large archive is
still copied through SQLite and normally decompressed into a memory map before
serving assets, which raises peak memory and makes partial transfer difficult.
It remains useful as a compatibility schema and for small packages.

### SQLite with immutable chunks

This is the recommended local design. Metadata and revision state stay in
SQLite. The web payload is split into bounded content-addressed chunks and
indexed by logical path and byte range. Chunks can be read incrementally,
deduplicated, checksummed and garbage-collected after old revisions expire.
SQLite remains offline-first and easy to ship with the Rust binary.

### PostgreSQL on the desktop

This adds a server process, upgrade policy, authentication and recovery work to
every installation. It is not appropriate as the local default. PostgreSQL can
be used by a future repository service where concurrent writers, central
catalogues and server-side authorization are required.

### Direct network database access

The browser would need database credentials, network retry behavior and a
policy for untrusted app metadata. It couples the renderer to database schema
and exposes a large attack surface. The proposal rejects this path. Remote
distribution uses HTTPS APIs for signed manifests and ranged chunk transfer.

### Filesystem objects with database metadata

This reduces database growth and can use ordinary file streaming. It preserves
two consistency domains, however. A crash between a file rename and a database
commit can leave orphaned or missing content. It is acceptable as an optional
blob backend behind the same store interface, but the default local backend
should commit metadata and content references in one SQLite transaction.

## Capabilities

### New Capabilities

`database-managed-app-storage` defines the local application store, its import
boundary, revision lifecycle, asset serving contract, migration path and remote
repository boundary.

### Modified Capabilities

- `local-app-installations` moves catalogue, revision and asset access behind
  the `AppStore` service while preserving the current manager commands.
- `plaoc-web-bundles` keeps the existing manifest and ZIP import contract while
  adding immutable revisions, bounded asset reads and migration from the legacy
  SQLite row shape.

## Impact

The application manager, PLAOC scheme handler, profile derivation and acceptance
fixtures will call the store service instead of opening `local-apps.sqlite3`
directly. The first implementation remains compatible with official CEF on
Intel macOS and is structured so WKWebView, WebView2 and Android WebView can
reuse the same Rust storage service later.

The migration needs a one-time backup and may temporarily use extra disk space
while the old archive rows are converted to chunks. Old revisions are retained
until the configured retention policy allows garbage collection. The manager UI
can continue to display metadata from the active revision while the store
performs background chunk cleanup.

## Acceptance gate

This is an architecture proposal. It is ready for implementation only after
the schema, package signature policy, retention defaults, remote repository
boundary and compatibility behavior are reviewed. Implementation must add
tests before the change is archived.
