## 1. Windows host and packaging

- [x] 1.1 Add the x64 Windows CEF host and official GUI bootstrap entry point.
- [x] 1.2 Pin CEF 156.0.31, verify the archive digest and verify the CEF API hash.
- [x] 1.3 Add Windows release packaging with runtime resources and locales.
- [x] 1.4 Add the named single-instance mutex and existing-window activation.

## 2. Native windows and taskbar

- [x] 2.1 Create independent Desk, Browser, JMM and installed-app surfaces.
- [x] 2.2 Keep tab views grouped by their owning surface and preserve document state.
- [x] 2.3 Add a non-activating topmost taskbar with accessible native controls.
- [x] 2.4 Add Desk workspace hide and restore with closed and minimized-window filtering.
- [x] 2.5 Bound the taskbar to the work area and support overflowing application entries.
- [x] 2.6 Remove duplicate taskbar smoke diagnostics from the product path.

## 3. Acceptance and parity follow-up

- [x] 3.1 Add an isolated Windows native acceptance runner and fixture applications.
- [x] 3.2 Verify one Desk window, five application entries, switching and workspace restoration.
- [x] 3.3 Verify minimized restore, application close, Desk close recovery and clean shutdown.
- [x] 3.4 Verify repeated launch does not create a second Desk window.
- [x] 3.5 Run formatting, Clippy, 44 shared tests, packaging and the Windows acceptance flow.
- [ ] 3.6 Port the complete Mac navigation, profiles, JavaScript, message-port and manager acceptance flows.
- [ ] 3.7 Compare Windows behavior against the reference application and record intentional differences.
