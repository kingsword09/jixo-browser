## ADDED Requirements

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
