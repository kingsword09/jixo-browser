# dwebview-profiles Specification

## Purpose

Keep web and browser data scoped to a DWeb module, profile and optional private session.

## Requirements

### Requirement: Select persistent DWeb profiles

The Rust browser SHALL identify persistent profiles by module ID and profile name, and separate their CEF storage.

#### Scenario: Isolate named profiles

- **WHEN** two profiles visit the same origin
- **THEN** a cookie or local storage value in one SHALL NOT become visible in the other

### Requirement: Bound private sessions to their views

Private tabs SHALL share memory-only web and library data within the same session and discard it when the last view closes.

#### Scenario: Reuse an active session

- **WHEN** a new tab or popup is created in a private session
- **THEN** the new view SHALL see that session's cookies and local storage

#### Scenario: End a session

- **WHEN** the last private tab is closed and a fresh session is opened
- **THEN** previous private cookies and local storage SHALL be absent and private visits SHALL NOT be in the normal profile history
