## Reference

The pinned upstream DeskNMM.kt registers desk.browser.dweb as a service and desktop. DesktopV2View.kt provides the launcher grid and search. DesktopWallpaper.kt draws overlapping colored circles. DesktopWindowsManager and the running application map provide activation semantics. The macOS host uses native windows alongside the local Desk surface.

## Design

An ordinary launch starts Desk. Explicit URLs remain directly launchable. The desktop uses one local HTTPS origin in the normal session. Its resources come from the Rust registry and bundled assets. Only the native host owns the running window map. User gestures on known dweb://open links activate applications. Local search runs without sending queries or reading external pages. The taskbar indicates running instances without publishing tab titles, web addresses or private documents.

## Verification

Verify the local page and application categories, escaping, search and launch from a renderer, duplicate activation, taskbar restore, closing a window, catalogue changes and private profile boundaries. Re-run the signed Intel macOS host with the loopback fixtures.

## Intel Mac results

The release passed formatting, Clippy, all-target checks, 38 Rust tests and all 13 signed-app flows. The 33-stage window flow verified the bundled assets and search in the renderer, launched four applications from Desk, checked five native windows, restored a live draft from the taskbar, verified close indicators, reopened Desk and selected the same browser document. The fixture and native file chooser runs both observed the new name after update and the removed icon after uninstall. See docs/macos-desktop-acceptance.md for the screenshot and the remaining differences.
