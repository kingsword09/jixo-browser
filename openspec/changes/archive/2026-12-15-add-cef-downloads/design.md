## Decisions

Follow BrowserDownloadController.kt and DownloadStore.kt for active and finished entries. Store stable database IDs independently of CEF's per-session IDs. Keep callbacks only while a transfer exists. Persist the actual completed filename, byte count, media type and status. A user can pause, resume or cancel a live download. Removing a terminal row leaves the file intact.

Use CEF's save dialog in a normal session. In the loopback fixture, a fixed path within the newly created profile lets the runner verify the response without using the user's Downloads folder. Test mode declines any unrelated download.

## Acceptance details

The first cancellation check exposed a timing issue with a full-page refresh every 300 ms. Progress updates now redraw at most once per two seconds while state changes refresh promptly. The test resolves controls after two animation frames, clicks Pause, Resume and Cancel in the actual downloads document, and checks CEF status transitions. The first file is compared with all 2,097,152 expected bytes. A third transfer shows the actual macOS save panel with a designated fixture name. The app cancels only this panel and the runner checks that the two canceled destinations were never created.

The browser regression suite uses a fresh mock keychain and a host resolver rule that prevents external domain lookups during the acceptance runs. Normal browsing uses the system keychain and normal host resolution.

On 2026-12-15 the packaged Intel Mac build passed three consecutive 29-stage runs, the separate sandbox check and ten Rust tests. During fast closure of the last web tab, two of three runs logged a transient CEF GPU overlay mailbox error before reaching the new home page. The three runs all continued through home, library, downloads and normal shutdown. Window compositing remains a separate verification item.
