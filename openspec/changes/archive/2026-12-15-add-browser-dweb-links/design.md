## Context

BrowserNMM.kt registers dweb://search with q and dweb://openinbrowser with url. It also binds /search and /openinbrowser as module GET routes. AppBrowserTarget in web/data/CONST.kt names _self, _blank and _system. Search targets the current view. Open defaults to a new page, including an unknown target.

## Decisions

Parse the query once and resolve the payload with the active profile's provider. Only credential-free HTTP and HTTPS destinations are eligible. Reject nested DWeb schemes, browser-internal pages and local file destinations. The file://web.browser.dweb aliases are dispatch inputs in trusted browser chrome and never access the file system. Ordinary web requests for a DWeb link require a user gesture in the selected main frame and must not be redirects. A posted action rechecks the tab and document. Tests resolve the system handler without opening a user's external browser.

## Verification

Exercise typed and clicked links using the built application. Assert destination, history, tab identity, query encoding, invalid destinations and suppressed non-user navigations.

## Intel Mac verification

The packaged CEF app passed the 10-step route flow twice on macOS 13.7.8. The test starts with an encoded launch URI and checks a scripted click is ignored. A renderer mouse click opens a separate tab with the nested query and fragment intact. A typed search, module alias and Back retain the same tab. File access is rejected. NSWorkspace resolves the system target without dispatching it externally during the test. A clicked link in a new private tab inherits the same session and localStorage marker, and neither private URL appears in the four-row normal history. The real external launch and a global macOS scheme registration are outside this acceptance.

The locked build, 19 Rust unit tests, Clippy, packaging, signed bundle, sandbox, normal navigation, downloads, profiles, JavaScript and port flows passed. Some CEF processes printed task_policy_set diagnostics during shutdown and still exited normally.
