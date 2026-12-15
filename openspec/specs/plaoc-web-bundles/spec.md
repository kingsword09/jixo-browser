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

### Requirement: Read ranges of verified application assets

The local www host SHALL serve satisfiable single byte ranges of an application asset with a 206 response, matching Content-Range and exactly the requested bytes.

#### Scenario: Read an asset in parts

- **WHEN** a frontend requests a bounded, open-ended or suffix byte range
- **THEN** the response provides the corresponding portion of the asset, limited to the available bytes

#### Scenario: Start past the end

- **WHEN** a valid single byte range cannot be satisfied
- **THEN** the host returns 416 with the total asset size and no content

#### Scenario: Inspect a resource

- **WHEN** the client sends HEAD
- **THEN** the response reports the full length of the asset and contains no body

#### Scenario: Play local video

- **WHEN** a local application loads the supported WebM test file and seeks to a different time
- **THEN** CEF decodes the frame at the requested position in the application profile
