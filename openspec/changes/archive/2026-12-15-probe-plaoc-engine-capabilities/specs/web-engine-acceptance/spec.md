## ADDED Requirements

### Requirement: Measure the verified application origin

The compatibility suite SHALL exercise portable functional, offline HTML5test and WebGPU workloads from the verified local package in its own HTTPS profile and publish results only after the host exits normally.

#### Scenario: Measure a preview and installed package

- **WHEN** the runner packages a compatibility fixture for each launch path
- **THEN** it checks the active origin and records actual page results, adapter information, readbacks and executable identity

#### Scenario: A case requires a dynamic server

- **WHEN** the static application lacks a fixture endpoint required by a case
- **THEN** the runner identifies the skipped case explicitly and excludes it from that origin's pass count

#### Scenario: A web feature fails

- **WHEN** the browser cannot complete a feature operation
- **THEN** the report retains the observed failure separately from feature exposure and unexecuted cases
