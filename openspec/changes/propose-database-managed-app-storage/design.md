## Current implementation audit

The current Rust path is already database-backed at the archive level.

- `apps::Management` reads a selected `metadata.json` and its neighbouring ZIP.
- `Manifest::read` validates regular files, package size and the SHA-256 value.
- An immediate SQLite transaction creates `applications` and replaces one row
  containing `id`, a random `revision`, `metadata` and `archive`.
- `apps::discover` reads metadata from SQLite in read-only mode.
- `Entry::load` reads the archive BLOB, verifies it again and expands `usr/www`
  entries into memory before the CEF scheme handler serves them.
- Uninstall deletes the row. Preview entries remain tied to the selected package
  files and are never installed.

The new store must preserve this behavior while separating package import,
revision state and asset reads. The existing table is treated as migration
input, not as a public API.

## Storage boundary

Add a Rust `AppStore` service with these logical operations.

```text
open(root, policy) -> Store
list(profile) -> [AppSummary]
stage_package(source) -> StagedRevision
activate(staged_revision, expected_active_revision) -> AppRevision
rollback(app_id, target_revision) -> AppRevision
remove(app_id, expected_active_revision) -> ()
open_asset(app_id, revision, path, range) -> AssetReader
export(selection, destination) -> ExportReport
import(source, policy) -> ImportReport
backup(destination) -> BackupReport
recover() -> RecoveryReport
```

The manager and DWeb scheme handler use this service. They do not build SQL
statements and do not receive a filesystem path to an application payload.
`AppStore` returns immutable metadata and bounded readers. A reader owns the
store snapshot needed for its request and can be closed before garbage
collection advances.

## Recommended SQLite schema

The names below are a logical schema. The implementation may choose equivalent
names if the constraints and indexes remain intact.

```sql
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;

CREATE TABLE store_meta (
  key TEXT PRIMARY KEY NOT NULL,
  value BLOB NOT NULL
);

CREATE TABLE applications (
  app_id TEXT PRIMARY KEY NOT NULL,
  active_revision TEXT,
  state TEXT NOT NULL CHECK (state IN ('active','removing','quarantined')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  FOREIGN KEY (app_id, active_revision)
    REFERENCES app_revisions(app_id, revision)
);

CREATE TABLE app_revisions (
  app_id TEXT NOT NULL,
  revision TEXT NOT NULL,
  version TEXT NOT NULL,
  manifest_json BLOB NOT NULL,
  manifest_hash BLOB NOT NULL,
  package_hash BLOB NOT NULL,
  package_size INTEGER NOT NULL,
  signature BLOB,
  signer TEXT,
  state TEXT NOT NULL CHECK (state IN ('staged','ready','active','retained','quarantined')),
  created_at INTEGER NOT NULL,
  verified_at INTEGER,
  PRIMARY KEY (app_id, revision),
  UNIQUE (app_id, package_hash),
  FOREIGN KEY (app_id) REFERENCES applications(app_id) ON DELETE CASCADE
);

CREATE TABLE blobs (
  digest BLOB PRIMARY KEY NOT NULL,
  size INTEGER NOT NULL,
  bytes BLOB NOT NULL,
  created_at INTEGER NOT NULL,
  CHECK (length(bytes) = size)
);

CREATE TABLE revision_files (
  app_id TEXT NOT NULL,
  revision TEXT NOT NULL,
  path TEXT NOT NULL,
  mime TEXT NOT NULL,
  size INTEGER NOT NULL,
  digest BLOB NOT NULL,
  PRIMARY KEY (app_id, revision, path),
  FOREIGN KEY (app_id, revision)
    REFERENCES app_revisions(app_id, revision) ON DELETE CASCADE,
  FOREIGN KEY (digest) REFERENCES blobs(digest)
);

CREATE TABLE install_transactions (
  transaction_id TEXT PRIMARY KEY NOT NULL,
  app_id TEXT NOT NULL,
  revision TEXT,
  expected_active_revision TEXT,
  state TEXT NOT NULL CHECK (state IN ('staging','verifying','committing','committed','aborted')),
  error TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE gc_marks (
  digest BLOB PRIMARY KEY NOT NULL,
  retain_until INTEGER NOT NULL,
  FOREIGN KEY (digest) REFERENCES blobs(digest) ON DELETE CASCADE
);
```

The active pointer is updated only after every manifest, signature, file path,
chunk size and digest check has succeeded. The foreign key is intentionally
composite so an active revision cannot point at another app. A content digest
can be shared by many revisions. A revision remains addressable even when it
is no longer active until retention and garbage collection remove it.

The initial chunk size should be 1 MiB for local packages. The store policy can
select 256 KiB for small devices or 4 MiB for large media packages. A chunk is
immutable and is never modified in place. A future external blob backend can
implement the same digest and range contract.

## Package ingestion and activation

1. The manager copies the selected package into a private staging stream. The
   source may be a local ZIP, an HTTPS response or an imported export. The
   source path is not retained as application state.
2. The importer parses `metadata.json`, validates the application ID, version,
   package limits, signature policy and canonical manifest hash. It rejects
   reserved IDs, duplicate paths, symlinks, traversal names, server files and
   compressed or expanded size limits before activation.
3. The importer streams `usr/www` files into content-addressed chunks. It
   records the file index and a package digest in `install_transactions`.
   Chunks already present are reused after their size and digest are checked.
4. A short SQLite write transaction inserts the immutable revision and changes
   `applications.active_revision` only when the caller's expected revision still
   matches. A stale manager confirmation receives a conflict error.
5. The old active revision becomes `retained`. It stays runnable for open
   documents and remains eligible for rollback until the retention policy
   expires.
6. Recovery marks unfinished transactions aborted, removes unreferenced chunks
   after a grace period, and leaves the previous active pointer unchanged.

The database transaction is intentionally short. Downloading, decompression and
hashing do not hold the writer lock. This keeps reads responsive while still
making the visible revision change atomic.

## Asset serving

The CEF scheme handler resolves the requested origin and path through
`AppStore::open_asset`. It checks the application ID, selected revision, URL
normalization, HTTP method and byte range. It reads only the chunks covering the
requested range and returns an `Asset` with the declared MIME type. The handler
continues to reject `usr/server`, malformed percent encoding, path traversal,
unknown origins, unsupported methods and invalid ranges.

The initial implementation may materialize a bounded `Arc<Vec<u8>>` for one
asset. It must not materialize the whole package. A later streaming reader can
feed CEF's response callbacks directly without changing the store contract.

## Migration from the current table

Migration runs before catalogue discovery and is idempotent.

1. Acquire the store lock and copy `local-apps.sqlite3` with SQLite's backup
   API. If the backup cannot be made, the application starts in read-only mode
   and reports the repair action.
2. Check `store_meta.schema_version`. A missing value with the current
   `applications(id, revision, metadata, archive)` columns is version zero.
3. For every valid legacy row, parse the manifest, verify the archive hash and
   expand only the web entries into chunks. Preserve the legacy revision as a
   migration alias while assigning a new immutable revision identity.
4. Insert the new rows and active pointer in one migration transaction. Invalid
   rows are moved to a quarantine report with the reason and original digest.
5. Set the schema version and write a migration receipt containing counts,
   hashes, source database size and timestamp.
6. Keep the legacy columns until the receipt has been verified on the next
   launch. A later maintenance operation can drop them after an export and
   backup have succeeded.

A database that contains only a preview has no migration work. Existing
`metadata.json` plus ZIP packages remain valid import sources throughout the
transition.

## Backup, export and restore

Local backup uses the SQLite online backup API or `VACUUM INTO` while honoring
the WAL file. A raw copy of only the main database file is not a valid backup
when a WAL is active. The backup includes the schema version, store policy,
active revisions and all retained chunks needed by those revisions.

Portable export uses a versioned `.dwebstore` container. It contains a canonical
manifest, revision records, chunk files named by digest, a signature or hash
index and a final index digest. Import verifies every digest before a revision
can become active. Export and import do not expose SQL to applications.

Restore writes a new store, runs integrity checks and atomically swaps the store
directory while no browser process has an open store connection. A failed
restore leaves the old store available.

## Remote repository boundary

The remote design is a repository protocol rather than a database connection.

- `GET /apps/{id}/revisions` returns signed revision summaries and policy data.
- `GET /blobs/{digest}` supports HTTPS range requests and resumable downloads.
- A client verifies the signed manifest, package hash and each chunk digest
  before local activation.
- Upload, publish, revoke and yanking are server operations with authenticated
  roles. The browser only downloads and activates revisions unless a future
  administrative client is explicitly enabled.
- Sync conflicts are resolved by app ID, version, package digest and signer.
  Equal versions with different digests are rejected until a policy chooses a
  winner. A newer version does not automatically bypass a revoked signer.

A server may use PostgreSQL for normalized metadata and an object store for
  chunks. PostgreSQL large-object APIs are not required. The browser never
  receives a PostgreSQL credential or a SQL query endpoint. A local mirror is
  always the source used by the renderer, so an offline launch remains
  deterministic.

## Security and failure handling

- Canonicalize and validate IDs, versions, manifests, paths, MIME types, chunk
  sizes and total expanded bytes before insertion.
- Verify signatures before trusting a remote package. Hashes authenticate
  bytes but do not identify a publisher.
- Treat a failed or corrupt row as quarantined. Do not silently fall back to an
  arbitrary file from the old package directory.
- Use a single writer connection, a busy timeout and bounded reader lifetime.
- Set SQLite limits for SQL length, BLOB length, attached databases and page
  count. Enforce per-app and global quotas before staging starts.
- Revoke active revisions on uninstall only after open views close or receive a
  stable `application removed` error. Existing renderer documents cannot read a
  new asset after revocation.
- Never expose database paths, staging paths, chunk digests as host paths or
  remote credentials to JavaScript.

## Performance and resource targets

The implementation must measure rather than infer these values.

| Workload | Measurement | Target for Intel macOS acceptance |
| --- | --- | --- |
| Catalogue open | cold start latency and RSS | no full archive scan, p95 under 100 ms for 100 apps |
| Metadata listing | query latency and allocations | p95 under 20 ms for 1,000 revisions |
| First asset read | time to first byte and RSS delta | one chunk plus bounded decompression buffer |
| 10 MiB asset range | throughput, copies and peak RSS | no package-sized allocation |
| Update | download, verify and activation time | active pointer changes once, with old revision runnable |
| Crash during activation | recovery time and active revision | previous or fully verified revision only |
| Deduplicated update | bytes written and disk usage | unchanged chunks are not rewritten |
| Backup and restore | wall time, bytes and integrity | restored active digests match source |

The measurements must include a current archive-BLOB baseline. The baseline is
kept so a chunked implementation cannot claim success by moving work into an
unmeasured staging process.

## Verification plan

Rust tests cover schema migration, canonical manifests, revision conflicts,
chunk deduplication, range math, quotas, garbage collection and corrupted
records. Fault-injection tests terminate a writer at each staging and commit
boundary, reopen the store and verify that the active revision is valid.

The packaged official-CEF acceptance runs on Intel macOS. It installs a legacy
database fixture, starts two independent app views, reads a small asset and a
large ranged asset, updates the app, opens the old view, rolls back, exports and
restores the store, then uninstalls it. The run checks that ordinary web pages
cannot access the store and that a private profile cannot discover an installed
app. A mock HTTPS repository exercises signed manifest download and resumable
chunk fetch without requiring PostgreSQL.

Later WKWebView, WebView2 and Android WebView adapters reuse the same store
acceptance vectors. Their engine-specific scheme handlers are not part of the
first local storage implementation.
