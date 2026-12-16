## Design

Follow the independent native floating bar in the pinned upstream TaskbarV2View.desktop.kt. Model the temporary hide and reveal operation after TaskbarControllerBase.toggleDesktopView. Use an AppKit nonactivating panel above ordinary application windows. Keep controls in a stable order so switching windows cannot move the next click target. App buttons use native symbols or the verified application's short name.

Build a front-to-back snapshot of eligible visible windows and store weak references. Restore surviving entries back-to-front. Skip unrelated windows, previously minimized windows and closed instances. Reopening a member individually must remain possible. Arrange the bar inside the display work area and snap to its nearest side after dragging. Use AppKit animation only if Reduce Motion is off. Hide the bar outside the desktop session and in fullscreen.

Desk renders each installed application once, in the searchable grid. The host owns the running list and does not inject it into the page. Show the native panel when Desk and at least one application are open. With only Desk open, the grid occupies all available space below the search field. Closing Desk during a temporary reveal restores the hidden workspace.

Every CEF surface uses AppKit's transparent full-size content titlebar. The
Desk surface keeps the transparent titlebar without an accessory because its
web launcher is the settings surface. Browser, JMM and PLAOC surfaces add a
small native application icon button. Its action opens an application-scoped
native settings panel carrying the surface's module ID and title.

## Verification

Use the local five-window application fixtures, scoped native titlebar gesture, live drafts, real panel button actions and native state queries. Verify that the CEF view count stays unchanged on show-desktop and restore. Repeat automatic bundle, manager, navigation and desktop acceptance on Intel macOS.
