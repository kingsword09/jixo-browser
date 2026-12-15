# browser-performance Specification

## Purpose

Establish repeatable measurements of resource usage by the complete macOS browser.

## Requirements

### Requirement: Benchmark the packaged application

The performance suite SHALL use isolated local content to measure startup, script execution, frame intervals, CPU time, physical footprint and distribution size.

#### Scenario: Repeat the workload at several tab counts

- **WHEN** one, five or ten tabs open the fixture
- **THEN** the runner verifies readiness of all pages, records the active page workload and includes the host and its child processes in resource measurements

#### Scenario: Prevent partial results from appearing complete

- **WHEN** any run has a missing page, missing process counters, invalid frame results or an abnormal exit
- **THEN** the runner fails and does not publish a completed report

### Requirement: Attribute process usage and package size

The benchmark SHALL report resource usage by process role for idle and active intervals, independently of the total and without counting a process twice.

#### Scenario: Record a CEF sample

- **WHEN** the app and helpers are sampled
- **THEN** the report includes process counts, CPU time, physical footprint, peak sampled footprint and RSS for every observed role and aggregate process group

#### Scenario: Invalid process membership

- **WHEN** a sampled process restarts, changes role or is missing from a timed interval
- **THEN** the measurement fails before a complete report is published

#### Scenario: Reconcile the application package

- **WHEN** the signed application is measured
- **THEN** the host, framework, helper bundles and remaining files account for the entire file size with the compressed distribution measured separately
