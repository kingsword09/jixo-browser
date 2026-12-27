# nsh-browser-shell Specification

## Purpose

Provide a pinned Solid Glass browser interface on macOS and Windows while keeping browser state, CEF hosting and native window lifecycle in Rust.

## Requirements

### Requirement: Consume the pinned Solid Glass public component layer
The desktop browser chrome SHALL consume the public `src/sg/**` layer and pinned theme from a fixed `nsh-solid-glass` release. Demo pages and preview-only modules SHALL NOT be imported by the product shell. NSH runtime crates used by the browser SHALL be pinned consistently to version `0.11.0`.

#### Scenario: Build the browser shell from the pinned public layer
- **WHEN** the desktop browser is built from a clean checkout
- **THEN** its Solid Glass source revision and theme are deterministic, and no demo gallery code is included in the browser bundle

### Requirement: Keep browser semantics and native CEF hosting in Rust
Replacing the browser chrome presentation SHALL preserve Rust ownership of browser navigation, tabs, profiles, DWeb routing, module management and CEF child-browser lifecycle. The NSH UI SHALL communicate with the host through a typed, versioned command and snapshot contract and SHALL mount the registered `dweb.cef_view` native component for web content.

#### Scenario: Use browser chrome without changing engine ownership
- **WHEN** a user operates navigation, tab, bookmark or application actions from the Solid Glass shell
- **THEN** the action is sent to the Rust host through the established protocol, the host applies the browser behavior, and the host sends the updated UI snapshot back

#### Scenario: Preserve the native web content viewport
- **WHEN** the Solid Glass root is mounted on macOS or Windows
- **THEN** the host-owned CEF child browser remains mounted inside `dweb.cef_view` and the shell's layout does not cover or intercept the CEF viewport

#### Scenario: Keep the Windows CEF child visible in its owning AppView
- **WHEN** a Windows browser surface is shown through its NSH `AppView`
- **THEN** the Solid Glass root and its `dweb.cef_view` native window remain in the visible AppView main window and the selected CEF child is visible

### Requirement: Verify NSH 0.11.0 shell compatibility on supported desktop hosts
The integration SHALL preserve existing desktop window, input, accessibility, CEF and shutdown behavior while upgrading the shared NSH runtime crates to `0.11.0`.

#### Scenario: Validate an NSH runtime upgrade
- **WHEN** the 0.11.0 UI shell change is accepted
- **THEN** Rust unit and lint gates pass, OpenSpec validates strictly, and available macOS and Windows target checks and live acceptance suites are recorded accurately

#### Scenario: Close one Windows surface without quitting the workspace
- **WHEN** the last window of one NSH AppView closes while other browser surfaces remain open
- **THEN** Rust retains control of application exit, disposes that host once its browsers close and keeps the other surfaces usable

#### Scenario: Close the last Windows surface before the last CEF callback
- **WHEN** NSH requests loop exit while the final browser close or hidden-host cleanup is pending
- **THEN** the owning UI thread continues pumping until the final CEF close callback and deferred NSH host disposal have completed, before releasing the shell
