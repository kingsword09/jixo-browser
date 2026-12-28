## Decision

Use a fresh schema version with `apps`, immutable `app_revisions`, `revision_files`, and SHA-256-addressed `asset_chunks`. A file index maps an app revision and normalized `usr/www` path to MIME, file size, whole-file digest and ordered chunk digests. One-megabyte chunks are stored as immutable SQLite BLOBs and reused by digest.

Package import reads and validates the existing PLAOC metadata and ZIP format, expands only `usr/www` assets and builds a staged verified revision. Hash, ZIP path, file count, expanded-size, symlink and application icon rules remain enforced. A short immediate transaction inserts revision/index records and switches the active pointer only after staging succeeds. Expected-revision checks reject stale manager confirmations. Older revisions remain immutable and are not deleted by update or uninstall.

`Bundle` becomes an asset source abstraction. Preview bundles can use memory. Installed bundles use an `AppStore` reader that resolves an active revision and loads only the requested file chunks. The existing byte-range parser selects the needed chunk interval before data is materialized. Every loaded chunk is checked against its content digest. No package-sized archive or expanded-asset map is built at application launch.

The new schema sets WAL, foreign keys, full synchronous durability and a busy timeout. Opening the old archive-BLOB schema returns a clear unsupported-schema error. No automatic import, reset or migration is performed.

## Verification

Test chunk deduplication, range-to-chunk mapping, chunk corruption, active pointer races, retained revisions, uninstall and reinstall. Update bundle acceptance to query the active revision and chunk tables. Verify package source files can be deleted after installation, large resources can be ranged without loading unrelated files, and private profiles and ordinary pages cannot read store content. Run repository gates and macOS CEF acceptance.
