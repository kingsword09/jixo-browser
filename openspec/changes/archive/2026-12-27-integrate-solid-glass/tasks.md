# Tasks

- [x] 1. Validate this OpenSpec change with `openspec validate integrate-solid-glass --strict` before implementation.
- [x] 2. Pin `nsh-solid-glass` release `sg-v2.4.2` and confirm its immutable commit, public entrypoint, theme and NSH compiler version.
- [x] 3. Upgrade direct NSH crates and platform adapters together to `0.11.0`, preserving `--locked` and the existing minimal runtime features.
- [x] 4. Resolve compile-time API changes in macOS and Windows NSH hosts and retain a buildable Rust shell fallback during the compatibility spike.
- [x] 5. Add a reproducible application-owned TSX entry and bundle path that imports only Solid Glass public modules and the pinned theme.
- [x] 6. Prove that the Solid Glass root can mount `dweb.cef_view` and exchange typed browser snapshots/actions with Rust on the existing `AppView` hosts.
- [x] 7. Migrate browser chrome incrementally while preserving Rust-owned browser semantics, accessibility and tab-strip performance behavior.
- [x] 7a. Verify that the settings panel leaves room for the native viewport and preserves the settings and address accessibility labels.
- [x] 7b. Keep the Windows Solid Glass root and `dweb.cef_view` in the visible AppView main window so the selected CEF child remains visible.
- [x] 8a. Preserve the Windows final CEF close and hidden-host disposal order when NSH signals early quit, and assert the order in the live trace. The signed-in Windows Session 1 acceptance passed with all 6 created CEF browsers closed, all 6 native CEF containers destroyed, 5 immediate hidden-host disposals, and the final hidden-host disposal after the last CEF close and before native loop end.
- [x] 8b. Run formatting, locked tests, clippy, strict OpenSpec validation and available macOS/Windows target and live host checks. Pinned nightly checks passed on macOS arm64 and Windows x64 with 83 and 92 tests respectively. macOS arm64 and x64 target checks passed. Windows Release packaging and signed-in Session 1 GUI acceptance passed. The macOS arm64 live desktop and window acceptance passed.
- [x] 9. Remove the obsolete Rust chrome root and environment-selected fallback after parity acceptance, then re-run all applicable gates. The Solid Glass component tests cover the native CEF viewport, tab strip and overview, address editing, settings layout and accessibility, Windows titlebar close approval, and overflow menu entries. macOS live desktop/window acceptance and Windows live pointer acceptance passed with the Solid Glass root.
- [x] 10. Strictly validate and archive the accepted change, then commit it separately after all required platform acceptance is complete.
