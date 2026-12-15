## Context

The source of truth is DWebProfileStore.kt and DWebViewOptions.kt under next/kmp/dwebview/src/commonMain and the createMainBrowser function in DWebViewEngine.desktop.kt. The persistent key uses a module ID and padded URL-safe Base64 of the UTF-8 profile name. The incognito key appends a similarly encoded session ID. The Kotlin incognito key constructor interpolates the profile object while its parser expects a key string. This implementation uses the key string to ensure that the parser round-trips.

## Decisions

Keep the ordinary web.browser.dweb default profile and its existing root. Hash additional profile keys to a fixed-length component under the CEF data directory. Keep private CEF cache paths empty and use an in-memory application library. Browser views and popups in the same live session share a CEF request context. Dropping the last private view ends the session for subsequent opens with the same ID.

## Verification

Use independent same-origin documents to check cookies and localStorage from inside actual CEF renderers. Check a second tab of the same private session, a separate session, the ordinary profile and a fresh instance after the last private tab closes. Inspect the on-disk history and the cache path of each browser.

## Implementation notes

The CEF 156 [browser view](https://github.com/chromiumembedded/cef/blob/8078/libcef/browser/views/browser_view_impl.cc#L309-L346) associates each attached profile with a widget. The [widget implementation](https://github.com/chromiumembedded/cef/blob/8078/libcef/browser/views/widget_impl.cc#L38-L61) registers a theme observer per profile. Putting ordinary and off-the-record profiles in the same widget reproduced a duplicate observer error at view attachment. The shell keeps all browser objects alive and attaches only the selected session to the widget. A detached view cannot forward a close notification to the window. After beforeunload succeeds the UI task drops that view and continues the window close sequence.

The UI-thread client holds the correct library before adding a browser to the tree. The initial local navigation can fire before the tab has an ID in the tab list. Download controls check both the library instance and the row ID. The cookies and storage assertions do not imply that diagnostic logs, network observers, or explicitly saved files are erased.

## Intel Mac result

On 2026-12-15 the packaged x86_64 application passed the sandbox smoke test, the 32-step navigation and download suite, and three consecutive 15-step profile runs. The private popup read session A's data. Session B and the reopened A started empty. Both ordinary databases contained exactly their own two visit URLs and one bookmark. The original named tab retained a JavaScript variable across detachment and reattachment. Each run closed all six remaining tabs and exited normally. A separate named CLI launch used the expected hashed path. All 12 Rust unit tests, formatting, locked checks and Clippy passed.

The repeated observer error has a regression assertion. In two of the three full runs, Chromium emitted task_policy_set diagnostics during process teardown after the last assertion. The host returned success after CEF shutdown. Storage validation covers the CEF cache path, live same-origin DOM storage, cookies and the application databases. No claim is made about secure erasure or a full forensic disk audit.
