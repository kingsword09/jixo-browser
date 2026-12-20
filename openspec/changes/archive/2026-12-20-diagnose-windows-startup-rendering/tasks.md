# Tasks

- [x] 1. Strictly validate this change before implementation.
- [x] 2. Add opt-in structured traces for startup, pump/tasks, local resource/loading callbacks, and native viewport/paint dispatch.
- [x] 3. Build the pinned Windows package, capture a fresh-profile trace, and establish the cause against the macOS integration.
- [x] 4. Schedule a 33ms Windows pump heartbeat after idle CEF work and add a focused scheduler regression test.
- [x] 5. Document the diagnostic workflow, trace evidence, and root cause.
- [x] 6. Reject stale taskbar hit-test reports, remove unused bridge fields, and target-gate macOS-only helpers; run all strict gates and live Windows acceptance.
  - Passed: formatting, 77 locked unit tests, standard strict Clippy without lint overrides, all-target Windows x64 and macOS arm64 checks, and strict OpenSpec validation.
  - Passed: two final native-pointer Windows acceptance runs without startup tracing, including current Desk click geometry, fold/expand, single-instance relaunch, and clean CEF shutdown.
  - Corrected duplicate acceptance polling chains and mapped CSS tile coordinates through the real CEF client area; native input now checks the expected child HWND before clicking.
  - macOS GUI acceptance is unavailable on the Windows host.
- [x] 7. Validate and archive after acceptance passes.
