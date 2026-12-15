## Decisions

Mirror the protocol names in BrowserPage.kt, the four home destinations in BrowserHomePage.kt, the per-day URL deduplication and bookmark ordering in BrowserViewModel.kt, and the desktop HTTPS templates in SearchStore.kt. The downloads destination is added together with the download implementation.

Use a profile-local SQLite store with a separate row for each local calendar day and normalized URL. Only successful main-frame network pages without embedded credentials qualify. Generate script-free HTML in Rust, escape every site-supplied label, and serve it from a CEF scheme handler for a reserved .invalid hostname. A per-launch random path limits access to the running browser. The handler rejects subresources and does not expose a loopback server. Require a user gesture from the corresponding active internal page for updates.

## Verification

Check the store after reopening and exercise the signed CEF application against a loopback fixture. Exercise a main-frame click in the local UI, provider selection, internal route navigation and the difference between a request to an internal page and a request to change state.

## Intel macOS acceptance on 2026-12-15

Nine Rust unit tests passed. The first repeat of a click driven by the page title alone missed the home link. The fixture now waits for two animation frames and reads the rendered link bounds before sending CEF mouse events. Three consecutive 17-stage browser runs passed. The fixture reopened the application database read-only after CEF shutdown and found one bookmark, three distinct fixture addresses, no local page URLs and the selected Baidu template. The separate real renderer sandbox and JavaScript check also passed. Local selection was tested without sending keywords to the eight external providers.

A development run reproduced CEF's transient GPU overlay mailbox warning during rapid tab destruction. None of the three final repeats logged the warning. No graphics feature was disabled.
