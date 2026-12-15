## Why

A local preview disappears from the name service on exit. A user needs to keep more than one PLAOC application, reopen it without the source ZIP, and manage its version from a chosen browser profile.

## What Changes

- Support explicit local install, list, update and uninstall commands for a persistent browser profile.
- Discover installed applications on the next launch and verify the selected archive again before serving it.
- Test the packaged application across process boundaries and with invalid updates, missing originals and separate profiles.

## Capabilities

### New Capabilities

- `local-app-installations` covers a durable per-profile catalogue of verified PLAOC web frontends.

## Impact

Adds a SQLite database adjacent to the browser library. Commands are local to the executable. Web content cannot request an install, update or removal. This is a subset of JMM and excludes network distribution and the JavaScript process.
