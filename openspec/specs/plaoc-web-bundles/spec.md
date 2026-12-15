# plaoc-web-bundles Specification

## Purpose

Open the frontend of a locally selected PLAOC web bundle in a module-specific web view.

## Requirements

### Requirement: Verify local web bundles

The Rust browser SHALL validate the module ID, local bundle path, size, SHA-256 digest and ZIP web asset paths before launch.

#### Scenario: Reject corrupt data

- **WHEN** a supplied archive does not match its advertised size or digest
- **THEN** the browser reports the failure and does not load its web content

### Requirement: Scope web assets to the module

The host SHALL serve only verified usr/www assets to the application's CEF context at its www subdomain.

#### Scenario: Render the application

- **WHEN** a valid local bundle is selected
- **THEN** its index document can load same-origin scripts, resources and workers and use isolated web storage

#### Scenario: Request non-public content

- **WHEN** a page requests private server files or an unknown resource
- **THEN** the local resource handler returns a missing-resource response with no file contents
