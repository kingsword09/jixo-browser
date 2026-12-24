# Tasks

## 1. Rename project identity

- [x] 1.1 Rename the Cargo package, default run target, main binary, library crate, and CEF helper to `jixo-browser` / `jixo_browser` / `jixo-cef-helper`.
- [x] 1.2 Update `build.rs` link arguments and rename the build environment switches to `JIXO_*`.
- [x] 1.3 Regenerate `Cargo.lock` so the workspace package entry matches the new name.

## 2. Rename runtime identity

- [x] 2.1 Rename the default profile data directory to `Jixo Browser` on macOS and Windows.
- [x] 2.2 Rename the internal browser library origin to `https://browser.jixo.invalid/`.
- [x] 2.3 Rename the macOS bundle identifier to `com.jixoai.browser`, the measurement fixture identifier to `com.jixoai.motion-control`, and the frame-time queue label.
- [x] 2.4 Rename Objective-C selectors, Win32 window classes, the Windows single-instance mutex, and diagnostic process prefixes.
- [x] 2.5 Rename acceptance titles, smoke markers, fixture names, and temporary directory prefixes consistently across code and scripts.

## 3. Rename packaging and documentation

- [x] 3.1 Update macOS and Windows packaging scripts, bundle metadata, executable names, and README text to `Jixo Browser`.
- [x] 3.2 Update all current documentation and the PLAOC RFC project name.
- [x] 3.3 Record the bundle identifier and no-migration decisions in `docs/HANDOFF.md`, replacing the completed rename plan.

## 4. Keep historical records

- [x] 4.1 Leave `openspec/changes/archive/` and `docs/evidence/` unchanged as records of the previous identity.
- [x] 4.2 Document the surviving historical references in the change design.

## 5. Validate

- [x] 5.1 Run `cargo fmt --all --check`.
- [x] 5.2 Run `cargo test --locked`.
- [x] 5.3 Run `cargo clippy --locked --all-targets -- -D warnings`.
- [x] 5.4 Run `openspec validate rename-project-to-jixo-browser --strict` and `openspec validate --all --strict`.
- [x] 5.5 Archive the change and verify the updated startup diagnostics specification.

## 6. Platform acceptance

- [x] 6.1 macOS: package with `scripts/package-macos.sh` and run `scripts/test-bundle-macos.py` and `scripts/smoke-macos.py` against `dist/Jixo Browser.app`.
- [ ] 6.2 Windows: package with `scripts/package-windows.ps1` and run `scripts/test-windows-windows.ps1` on a Windows host. Not run in this change: no Windows host or MSVC toolchain was available on the validating Mac.
