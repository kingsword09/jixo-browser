# Tasks

- [x] 1. Strictly validate this change before implementation.
- [x] 2. Add a versioned AppStore schema with immutable revisions, active pointers, file indexes and content-addressed chunks.
- [x] 3. Stage verified PLAOC package assets, deduplicate chunks and atomically activate revisions.
- [x] 4. Route catalogue, preview/install manager and CEF resource requests through AppStore with bounded range reads.
- [x] 5. Add unit and packaged acceptance tests for deduplication, corrupt chunks, revision conflicts, retention, uninstall and source-file removal.
- [x] 6. Run repository gates, macOS target checks, packaging and available native acceptance.
- [x] 7. Strictly validate, archive and commit this change separately.
