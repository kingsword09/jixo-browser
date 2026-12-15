# dweb-module-discovery Specification

## Purpose

Discover implemented native DWeb modules and route browser requests to the registered owner.

## Requirements

### Requirement: Resolve built-in modules and deep links

The Rust host SHALL resolve installed built-in modules by ID, advertised category and exact deep-link authority.

#### Scenario: Inspect browser ownership

- **WHEN** the name service receives a query for web.browser.dweb or for the owner of dweb://openinbrowser
- **THEN** it returns the browser manifest, while dweb://open resolves to dns.std.dweb

#### Scenario: Inspect an unknown module

- **WHEN** an application ID has no installed owner
- **THEN** query returns JSON null and opening that ID creates no web view

### Requirement: Access built-in routes in a web view

The browser SHALL handle the read-only name service locally and dispatch user-initiated open requests in the selected session.

#### Scenario: Discover and launch a module

- **WHEN** a user opens the local module list and selects the browser module
- **THEN** the shell opens a browser page in the same profile without using a filesystem path

#### Scenario: Cross-origin request

- **WHEN** an unrelated web origin attempts to read the registry
- **THEN** the response is unavailable to that origin
