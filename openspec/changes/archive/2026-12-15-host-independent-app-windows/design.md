## Design

Use the controller and running-app semantics in the pinned KMP DesktopWindowsManager and MultiWebViewController. Each app identity gets a top-level CEF Alloy window with standard macOS controls. Keep a single process-wide catalogue and browser ID index. Local browser tabs stay in their own panel. Separate windows retain their own selected view. On reactivation restore a minimized window and retain its document. Route web links back to the browser and keep each application request context isolated. A closing window checks its own views for beforeunload. Closing the browser when a desktop is running must not quit unrelated apps.

## Verification

Check independent native handles, content visibility, bounds, minimized and restored state, fullscreen entry and exit, duplicate launch, per-window close and successful final shutdown. Re-run the actual preview and installation paths.

## Intel Mac evidence

The signed CEF host ran on macOS 13.7.8 with Stage Manager enabled. The test creates two distinct packages in a temporary catalogue and verifies four different AppKit window numbers with attached, visible CEF content. It checks isMovable, sets the first application frame to (104, 116, 696, 490), and compares the second frame with its original coordinates. The movement check is programmatic and does not simulate dragging a physical mouse.

A standalone AppKit control and the CEF window both lost focus while isMiniaturized remained false and isVisible true after a minimize request. The host now handles the yellow button and shortcut through AppKit, checks again after 800 ms and uses orderOut when another window is available and the request is still pending. Activating the app cancels a pending fallback. The test requires actual invisibility or miniaturization, a restored key window, the same CEF identifier, native fullscreen style on and off, and an unsaved draft retained in the renderer. Closing the app and then the browser leaves a usable second app and installer. The standard Dock thumbnail path on a desktop without Stage Manager remains unverified.

The clean release build passed 35 Rust tests, formatting, all-target checks and Clippy with warnings denied. Thirteen signed-app flows passed, including preview and installed packages from both fixtures, navigation, profiles, routes, modules, JavaScript and ports, both installation manager flows, the basic renderer and the independent window exercise.
