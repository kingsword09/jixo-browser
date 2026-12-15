## ADDED Requirements

### Requirement: Accept an actual macOS manifest selection

The Intel Mac browser SHALL review a local package selected in the system file dialog using the actual CEF selection callback.

#### Scenario: Select an application manifest in the native panel

- **WHEN** a user selects a valid manifest and confirms the native chooser
- **THEN** the host reviews that exact package and performs no installation until the separate review is confirmed

#### Scenario: Cancel selection

- **WHEN** a user dismisses the native panel without selecting a manifest
- **THEN** the catalogue remains unchanged and the user can reopen the chooser
