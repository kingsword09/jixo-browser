## 1. Review and contracts

- [ ] 1.1 Review the local SQLite versus remote repository boundary and record
  the decision in the RFC issue.
- [ ] 1.2 Freeze manifest, signature, chunk size, quota and retention policy
  defaults.
- [ ] 1.3 Define `AppStore`, `AssetReader`, `StagedRevision` and stable error
  types without exposing SQL or host paths.

## 2. Store and migration

- [ ] 2.1 Add schema versioning, foreign keys, WAL policy, busy timeout and
  integrity checks.
- [ ] 2.2 Add immutable revisions, active pointers, content-addressed chunks,
  file indexes, install transactions and garbage-collection marks.
- [ ] 2.3 Migrate valid rows from the current `applications` table and quarantine
  invalid rows with a receipt.
- [ ] 2.4 Add crash and fault-injection tests at every staging and activation
  boundary.

## 3. Package and serving paths

- [ ] 3.1 Keep `metadata.json` plus ZIP as an import source and verify all
  existing PLAOC path, digest and size rules.
- [ ] 3.2 Stream bounded chunks into the store without holding a writer lock for
  the complete download.
- [ ] 3.3 Update catalogue, manager and profile code to use `AppStore`.
- [ ] 3.4 Update the CEF scheme handler for active-revision lookup, range reads,
  cancellation and reader lifetime.
- [ ] 3.5 Add rollback, uninstall, retention and garbage-collection behavior.

## 4. Backup and remote boundary

- [ ] 4.1 Add online backup or `VACUUM INTO` handling that is safe with WAL.
- [ ] 4.2 Add versioned `.dwebstore` export and verified import.
- [ ] 4.3 Define signed manifest, resumable chunk and revocation messages for a
  future repository service.
- [ ] 4.4 Add a mock repository test without requiring PostgreSQL on the client.

## 5. Acceptance and measurements

- [ ] 5.1 Compare the current archive-BLOB baseline with chunked reads for cold
  start, metadata listing, first byte, range throughput, CPU, allocations, RSS
  and disk usage.
- [ ] 5.2 Run migration, update, rollback, backup, restore, concurrent-reader,
  quota and interrupted-write scenarios on Intel macOS with official CEF.
- [ ] 5.3 Verify ordinary web pages and private profiles cannot discover or read
  installed application content.
- [ ] 5.4 Validate and archive this change only after the issue decision,
  implementation tests and acceptance evidence are complete.
