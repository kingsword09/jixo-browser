## Why

Installed PLAOC packages are kept as one SQLite archive BLOB, then copied and expanded into a complete in-memory asset map when an application opens. Updates overwrite the previous package and the manager, catalogue and resource handler depend directly on the table layout.

## What Changes

- Introduce a Rust `AppStore` boundary as the authority for installed application metadata, revisions and assets.
- Replace archive BLOB rows with immutable app revisions, a transactional active-revision pointer, file indexes and content-addressed chunks.
- Stage and validate package files before activation, deduplicate verified chunks and serve individual resources and byte ranges from SQLite.
- Retain prior revisions for running readers and explicit rollback. Uninstall removes the active pointer and leaves retained data for garbage collection.
- Start a new schema directly. The legacy `applications(id, revision, metadata, archive)` database is deliberately incompatible and is not migrated.

## Boundaries

- `metadata.json` plus ZIP remains the package import format. It is not retained as runtime storage.
- SQLite is the local desktop authority. No PostgreSQL client, remote repository or SQL access is added.
- Portable export, remote sync, backup UI, and platform adapters beyond the current CEF hosts are deferred.
- DWeb pages never receive a database handle, SQL statement, chunk path, or host filesystem path.

## Modified Capabilities
- local-app-installations

## Impact

`src/apps.rs`, `src/bundle.rs`, `src/bundle/response.rs`, local app manager acceptance, and CEF resource serving.
