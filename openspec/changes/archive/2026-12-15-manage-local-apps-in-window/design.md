## Design

Follow JmmController.kt's installer review and version checks. The normal profile's manager offers a CEF file dialog for a local metadata.json file. Compare the submitted version with the current installation and show the ID, version, byte count, SHA-256 and missing publisher verification before writing. A removal review names the application and explains the retained site data.

The resource handler never executes a write. User gestures in the active, ordinary top-level manager view can trigger host actions. Bind confirmation to a random review URL and the originating tab. Invalidate consumed operations. Pin the reviewed content and installed revision so a later file replacement or concurrent update cannot change the decision. Keep validation and writes off the UI thread. Rebuild the ordinary catalogue after a successful change without requiring a process restart. Keep an active module intact by asking the user to close its views before updating or removing it.

## Verification

Use a disposable profile and local packages. Check read-only private contexts, nonexistent and stale operations, cancelled review, install, in-window discovery and open, update, removal and the persisted database. Exercise the native file dialog separately from deterministic fixture selection.

## Intel Mac results

On Intel macOS 13.7.8 the signed release passed the 21-stage window test and ten other browser and package flows. Formatting, locked checks, 30 Rust tests and Clippy passed. The window test opened and cancelled a real macOS panel, cancelled the first review, activated 1.0.0 via DNS, upgraded to 1.1.0, checked the replacement document, removed the installation and verified private restrictions. The resulting database contained no packages, retained two isolated web profiles and contained no manager URLs in the ordinary visit history.

The repeatable test passes selected files through the CEF callback. It does not verify an affirmative click in the native file panel. Attempts to preselect a file by setting its name and sending keys to the browser process did not produce a selection. During development an uninitialized CEF string out parameter caused a crash in cef_string_utf16_set. The fixed path supplies an initialized string, checks its output pointer and was exercised three times per completed run. Chromium also emitted intermittent task_policy_set warnings in previous navigation and profile exit flows, which exited normally.
