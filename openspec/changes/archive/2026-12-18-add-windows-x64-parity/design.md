## Design

Use CEF Views as the native Windows surface owner. Keep all CEF Views and shell
state on the CEF UI thread. Give Desk, Browser, JMM and each running application
one `Surface`, while tabs and related views remain grouped by that surface.

Use the official CEF GUI bootstrap with the pinned CEF 156.0.31 Windows x64
runtime. Verify the CEF API hash before initialization. Acquire a named local
mutex before initializing an ordinary browser process. CEF renderer and utility
processes continue through normal `execute_process` dispatch. A repeated user
launch activates the existing visible application window and exits without
creating another Desk surface.

Implement the taskbar as a frameless CEF Views window with `WS_EX_TOOLWINDOW`,
`WS_EX_NOACTIVATE`, and topmost placement. Keep the Desk control and one control
pair per running application. Bound the bar to the display work area and use a
CEF scroll view when the application list exceeds the available width. Store
weak references for the temporary show-desktop operation. Hide eligible live
windows, restore them in their original set, and remove closed or minimized
windows from restoration.

Keep application routing and local resource handling in the host. Use the same
library, profiles, bundle validation and DWeb link rules as the macOS host.

## Verification

Run the isolated Windows acceptance script with a fresh profile and five local
application fixtures. Verify Desk rendering and search, independent windows,
non-activating taskbar state, workspace hide and restore, minimized-window
restore, application close, Desk close recovery, and repeated launch behavior.
Run the package script against the pinned CEF archive and check its SHA-256.
Run formatting, Clippy and the shared Rust test suite.

The acceptance harness uses native pointer input for Desk and taskbar controls
that are visible in the bounded bar. It uses host focus for controls outside a
scrolled region. The complete macOS navigation, profile, JavaScript, message
port and manager acceptance flows remain follow-up parity work.
