# macOS x64 parity checklist

Reference is BioforestChain/`dweb_browser` `next/kmp` at `c3ea988e886b1944ade56017cb9bfc6a48862033`. Compare visible behavior, DWeb protocol behavior and lifecycle on Intel macOS. Each accepted OpenSpec change gets an individual Git commit.

| Area | Acceptance evidence |
| --- | --- |
| CEF host and package | Signed local bundle, real sandboxed renderer, local JS and frame callback, orderly app exit |
| Browser window and tabs | Compare launch, home page, navigation, address and search, tabs, popups, downloads, bookmarks, history, window actions, keyboard shortcuts and appearance with the reference |
| DWeb runtime | Compare DNS registry and lifecycle, HTTP and proxy routing, deep links, file scope and IPC framing with the reference |
| DWebView | Compare module profiles, temporary sessions, document-start and async evaluation, binary message ports, permissions, offscreen frames, input and multi-view layout |
| Web apps and desktop | Compare Desk and Taskbar, JMM install/open/update/uninstall, and installed app lifecycle using real reference application bundles |
| System modules | Verify the routes and desktop behaviors for device info, clipboard, sharing, shortcuts, notifications, location, biometrics, keychain, contacts, chooser, capture and permissions |
| Final macOS x64 verification | Run feature and compatibility checks on the same Mac as the reference, capture user-flow evidence and record remaining differences |

The implementation status for individual behaviors is recorded in the archived changes and capability specs.
