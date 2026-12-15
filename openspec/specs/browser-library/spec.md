# browser-library Specification

## Purpose

Let users revisit web pages and choose their search provider using a local, profile-specific library.

## Requirements

### Requirement: Save and remove bookmarks

The browser SHALL let users save web addresses, show newest entries first and remove individual bookmarks.

#### Scenario: Reopen a profile

- **WHEN** a user bookmarks a page and the same profile is reopened
- **THEN** its address and title SHALL appear in the bookmarks list

### Requirement: Track network page history by day

The browser SHALL record successful main-frame HTTP and HTTPS visits, deduplicating trailing-slash variations of the same URL on a local calendar day.

#### Scenario: Navigate repeatedly

- **WHEN** a user revisits a page or opens an internal page
- **THEN** the daily list SHALL contain at most one entry per web address and no internal page entries

### Requirement: Select a search provider

The browser SHALL use the saved profile preference when encoding keyword searches.

#### Scenario: Change the engine

- **WHEN** the user selects an engine on the local engines page
- **THEN** subsequent keyword input SHALL use that engine's HTTPS search template

### Requirement: Protect internal documents and actions

The browser SHALL serve its home, bookmarks, history and engines pages locally, reject subresource access and keep their contents out of the network.

#### Scenario: Reject an untrusted action

- **WHEN** a normal website attempts to change a bookmark or provider through a local action link
- **THEN** the browser SHALL leave the user's library unchanged
