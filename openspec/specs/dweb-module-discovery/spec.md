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

### Requirement: Discover and reactivate mounted applications

The name service SHALL resolve mounted local frontends in the launch profile and the application's own profile. It SHALL hide them from private browsing and keep native module ownership intact.

#### Scenario: Open a running frontend

- **WHEN** the user selects a mounted application in the module directory while its index is still open
- **THEN** the browser selects the live application view, retaining its document and profile

#### Scenario: Open after the last view closes

- **WHEN** the user opens the same mounted ID after closing all its views
- **THEN** the host creates a new view of the verified index in its original application profile

#### Scenario: Private session

- **WHEN** the user searches, queries or tries to open a mounted application from a private session
- **THEN** the application is absent and no persistent application view opens
