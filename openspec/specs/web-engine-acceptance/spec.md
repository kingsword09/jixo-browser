# web-engine-acceptance Specification

## Purpose

Measure the installed browser executable against repeatable local feature workloads.

## Requirements

### Requirement: Measure web features using isolated product runs

The compatibility runner SHALL launch the supplied browser bundle using a fresh profile per probe and save a machine-readable report including the executable identity and actual test results.

#### Scenario: Run on Intel macOS

- **WHEN** functional HTML tests, the offline score and WebGPU checks finish
- **THEN** the runner verifies receipt of each result and normal host exit before publishing a complete run

#### Scenario: Report partial capability

- **WHEN** a codec, GPU operation or web platform feature is missing, fails or times out
- **THEN** the report distinguishes this from a passing check and keeps API presence separate from functional assertions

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
