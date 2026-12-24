# Tasks

## 1. Define Jixo product labels

- [x] 1.1 Specify Jixo Browser, Desk, and taskbar labels while preserving DWeb protocol and module identifiers.

## 2. Update UI producers and checks

- [x] 2.1 Rename browser-owned home headings and browser document titles to Jixo Browser.
- [x] 2.2 Rename Desk masthead/title and native taskbar titles on both desktop hosts.
- [x] 2.3 Update macOS/Windows acceptance title checks and current smoke fixture wording.
- [x] 2.4 Rename browser SVG accessibility metadata and current docs/skill title references.
- [x] 2.5 Audit remaining Dweb/DWeb Browser phrases and verify all retained occurrences are technical, upstream attribution, or historical evidence.

## 3. Validate and accept

- [x] 3.1 Run `cargo fmt --all --check` and `cargo test --locked`.
- [x] 3.2 Run `cargo clippy --locked --all-targets -- -D warnings`.
- [x] 3.3 Run `openspec validate replace-dweb-product-branding --strict` and `openspec validate --all --strict`.
- [x] 3.4 Run the Windows package and live GUI acceptance on the connected Windows Rex desktop.
- [x] 3.5 Run relevant macOS application acceptance checks. The macOS multi-window, bundle, and manager checks passed. The Windows-window-specific script cannot run on macOS because sandbox access to the bundled CEF helper is denied.
