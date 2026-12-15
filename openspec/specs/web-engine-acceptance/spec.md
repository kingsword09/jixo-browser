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
