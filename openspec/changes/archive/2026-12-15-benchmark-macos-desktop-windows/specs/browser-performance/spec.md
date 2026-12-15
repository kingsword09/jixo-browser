## ADDED Requirements

### Requirement: Measure native desktop window costs

The Intel macOS benchmark SHALL sample the complete signed CEF process family at verified desktop states and report package and compressed distribution sizes.

#### Scenario: Compare multiple window states

- **WHEN** Desk is launched, a browser is opened, four applications are running, one application is put away and two applications are closed
- **THEN** the observer records window counts, CPU, physical footprint, peak sampled footprint, RSS, process count and role breakdown for each state

#### Scenario: Reject incomplete evidence

- **WHEN** a required state, process counter, role, completed window flow or clean shutdown is missing
- **THEN** no new complete report is published
