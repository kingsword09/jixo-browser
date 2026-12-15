## Reference

Follow the app map in JmmStore.kt, startup discovery in JmmNMM.kt and version ordering in JmmController.kt and helper/versionHelper.kt. Compare non-negative decimal components numerically, then by component count. The KMP compatibility exception for upgrading an unsupported JavaScript runtime is outside this static frontend host.

## Storage and activation

Use a per-profile SQLite transaction to commit the metadata, archive and a random installation revision together after verification. Refuse accidental overwrite, downgrade and update of missing IDs. A changed package has a different storage identity. Keep preview identities separate. Uninstall removes the active record and ZIP, leaving prior site data on disk and inaccessible to a new installation. Do not automatically delete an existing CEF cache directory.

Read only the catalogue metadata at browser startup. Verify the archive in a CEF file task on explicit activation, checking it still matches the selected revision. The ordinary profile lists the apps, each application sees itself, and private views see no applications. Changing the catalogue externally takes effect on the next browser launch. Management commands exit without opening a web view.

## Verification

Use disposable data roots and the release executable. Install more than one application, remove source files, list from a new process, check another profile, reject invalid updates and verify retained bytes, upgrade and uninstall. Launch a stored application in CEF and repeat the full package and discovery workflow. Check that a corrupt stored ZIP cannot execute. Keep the ordinary fresh-profile acceptance guard intact.

## Intel Mac results

The packaged release passed 28 Rust tests, formatting, locked checks and warning-free Clippy. All six existing CEF flows and four package workflows passed on macOS 13.7.8 x86_64. The latter covered previews and stored applications from both a Python ZIP and the installed @plaoc/cli 0.8.3. Each installed workflow used separate executable invocations to install two IDs, isolate a named profile, reject duplicate installs, same versions, downgrades and bad checksums, and force a transaction abort with a temporary SQLite trigger. The prior row, including the actual ZIP bytes, was unchanged after failures.

The test upgraded 0.9.9 to 1.0.0, deleted the original manifest and ZIP, and opened the stored frontend in a new CEF process. It used the CLI-generated database as a read-only catalogue fixture and a fresh, isolated web data directory. The renderer passed the 19-stage flow. Corrupting only the test database's ZIP then failed at the digest check without a frontend report. Removal left the other application and the named profile intact. A Rust test also verified a pending stale entry cannot read a reinstalled package even when the ZIP is identical. This run did not reuse an existing user's CEF profile or evaluate server JavaScript.
