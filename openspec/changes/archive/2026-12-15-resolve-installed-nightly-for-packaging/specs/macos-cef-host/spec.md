## ADDED Requirements

### Requirement: Package using an installed pinned nightly

The Intel macOS packaging script SHALL build with the repository's pinned toolchain when its binaries remain installed but the default Rustup shim is unavailable.

#### Scenario: Missing default Cargo shim

- **WHEN** an executable Cargo and rustc exist under the installed pinned nightly and the login shell cannot resolve Cargo
- **THEN** packaging uses that exact toolchain for the locked build and target directory lookup without editing the login shell or global settings
