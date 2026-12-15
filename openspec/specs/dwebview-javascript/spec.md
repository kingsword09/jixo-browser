# dwebview-javascript Specification

## Purpose

Allow Rust DWebView callers to initialize documents and receive awaited JavaScript results.

## Requirements

### Requirement: Initialize the main document before page code

A scripted browser view SHALL register host initialization before its first destination and retain that registration across top-level navigations.

#### Scenario: Navigate twice with the same view

- **WHEN** the first script in each destination reads an initialization marker
- **THEN** it sees the marker exactly once in each new main document

### Requirement: Resolve JavaScript expressions per browser

The host SHALL deliver the serialized result of an awaited expression or one error for rejection, malformed code, timeout and view disposal.

#### Scenario: Concurrent evaluations

- **WHEN** expressions complete out of order on the same view
- **THEN** the host associates every result with its originating request

#### Scenario: Closed view

- **WHEN** a view is closed during a pending evaluation
- **THEN** the caller receives one failure and a late result cannot complete the request again
