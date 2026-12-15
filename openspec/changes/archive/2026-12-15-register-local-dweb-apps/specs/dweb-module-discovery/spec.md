## ADDED Requirements

### Requirement: Discover and reactivate mounted applications

The name service SHALL resolve mounted local frontends in the launch profile and the application's own profile. It SHALL hide them from private browsing and keep native module ownership intact.

#### Scenario: Open a running frontend

- **WHEN** the user selects a mounted application in the module directory while its index is still open
- **THEN** the browser selects the live application view, retaining its document and profile

#### Scenario: Open after the last view closes

- **WHEN** the user opens the same mounted ID after closing all its views
- **THEN** the host creates a new view of the verified index in its original application profile

#### Scenario: Private session

- **WHEN** the user searches, queries or tries to open a mounted application from a private session
- **THEN** the application is absent and no persistent application view opens
