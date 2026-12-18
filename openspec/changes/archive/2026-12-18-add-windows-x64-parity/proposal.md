## Why

The project has an Intel macOS CEF host and Windows-specific code was being added
without an auditable OpenSpec change. Windows needs an explicit native ownership
model, a stable CEF distribution route, a single-instance policy, and acceptance
evidence for the Desk and independent application windows.

## What Changes

- Add the Windows x64 CEF host using the official GUI bootstrap and pinned CEF
  runtime.
- Provide independent native CEF windows for Desk, Browser, JMM and installed
  applications.
- Add a non-activating topmost Windows taskbar with Desk workspace hiding and
  restoration.
- Add a named Windows single-instance mutex and activation of the existing Desk
  window on repeated launches.
- Add Windows packaging and an isolated native acceptance runner.
- Record remaining parity work for navigation, profiles, JavaScript, message
  ports and manager acceptance flows.

## Capabilities

### Modified Capabilities

- `desktop-windows` gains a Windows x64 native window and workspace contract.
- `desktop-launcher` gains a Windows native taskbar and Desk integration.

## Impact

Windows x64 host code, CEF packaging, Desk assets and isolated acceptance tools.
The persisted profile and application bundle formats remain unchanged.
