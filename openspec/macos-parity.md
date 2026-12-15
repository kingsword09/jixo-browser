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

## macOS engine comparison order

1. Complete the Rust implementation against the official CEF bundle on Intel macOS. Track the remaining product behaviors above through individual OpenSpec changes. Record defects and intentional differences during final acceptance.
2. Build a separate Intel macOS WKWebView application in Rust after the CEF version is accepted. Share navigation, profile identity, library, DWeb routing and test fixtures. Give each backend its own rendering, callbacks, storage and permission integration. The WKWebView distribution must build and launch without CEF binaries.
3. Run both signed local applications on the same Mac and macOS version. Keep the viewport, visible foreground state, power conditions, media, origins and iteration counts fixed. Use separate clean profiles. Alternate the engine order when measuring performance. Report actual unavailable APIs, failed commands and skipped tests.
4. Compare real app flows, session isolation, popup lifecycle, DWeb networking, JS bridges, ports and worker storage. Replay the functional HTML, HTML5test, codec, WebRTC and WebGPU probes. Compare app size, incremental engine size, startup, page readiness, script latency, frame intervals, CPU, per-process physical footprint, persistent storage, and the change with multiple tabs. Include WebKit's attributed XPC processes and CEF helpers. Record missing process data as unknown.
5. Preserve raw results, reference source revision, app hashes, fixture identity, sample counts, medians and tails. A WKWebView sample harness or cefclient measurement cannot count as product acceptance. Any low-end machine comparison requires separately identified hardware.
