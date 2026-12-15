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
