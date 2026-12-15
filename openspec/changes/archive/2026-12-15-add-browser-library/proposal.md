## Why

The reference home page exposes bookmarks, history and search engine selection. Desktop users need these pages to work from their own browser profile.

## What Changes

- Serve Rust-generated browser pages locally through an official CEF scheme handler.
- Store bookmarks, daily deduplicated history and search preferences per profile.
- Add working home-page links, the corresponding about routes, bookmark actions and eight search providers.

## Capabilities

### New Capabilities

- `browser-library` provides profile-specific history, saved web addresses and search selection.

## Impact

A private SQLite database lives next to the CEF profile. The UI uses a reserved local origin. CEF handles rendering and navigation while Rust serves documents, validates actions and stores state.
