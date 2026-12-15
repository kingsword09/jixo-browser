## ADDED Requirements

### Requirement: Route external application links to the browser

The host SHALL preserve the application document and open an ordinary web link activated by the user in the launch browser profile. An application popup targeting the same origin SHALL keep the module profile.

#### Scenario: Activate an ordinary web destination

- **WHEN** a selected application opens an HTTP or HTTPS web link from an interactive main frame, including a new-window target
- **THEN** a separate browser tab loads the destination in the ordinary profile without a script opener

#### Scenario: Retain module state

- **WHEN** an application opens another document from its own verified origin in a popup
- **THEN** it can read the module's existing origin storage

#### Scenario: Block unintended navigation

- **WHEN** an application attempts to navigate to an unrelated DWeb host or silently replace itself with an external web page
- **THEN** its document stays active and the host opens no ordinary browser tab
