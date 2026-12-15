## ADDED Requirements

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
