## Context

Reference files under `next/kmp/browser/src/commonMain/kotlin/org/dweb_browser/browser/web` are `ui/BrowserBottomBar.kt`, `ui/BrowserPagerTab.kt`, `ui/BrowserViewModelRender.kt`, `model/BrowserViewModel.kt` and `model/page/BrowserHomePage.kt`.

## Decisions

Use CEF Views for the bottom strip and text input, with Rust owning stable tab identities, selection and address interpretation. Every tab has a live Alloy BrowserView. Hiding inactive views keeps the original document alive. Opening a popup attaches its own BrowserView to this window. A tab close must release only the relevant view. Closing the window allows CEF to process pending unload handlers and end its message loop.

The default search template is the HTTPS Bing entry from SearchStore.kt. Unsupported scheme input must stay local. The initial overview uses a native list of tab titles. The upstream thumbnail grid and per-engine configuration require later changes.

## Validation

Use deterministic loopback pages to exercise a real CEF session with separate navigation histories. Run the original renderer sandbox check again. Verify parsing and selection edge cases with Rust unit tests.

## Results on 2026-12-15

The packaged x86_64 build passed the original sandbox check and the 12-stage navigation check on macOS 13.7.8. At 1100 × 740 the content area was 1100 × 652 and the strip occupied the next 60 points. The test focused the actual text field, used a Return key event, went back and forward, reloaded, inserted a new tab, verified the old document's visibility state, clicked a real target-blank link, closed the popup and remaining tabs, and returned to the home page. Three repeated runs passed. One earlier run logged a transient GPU overlay mailbox error while the popup closed. The three repeats and final rebuilt package did not repeat that error.

A separate local check sent ⌘T, ⌘L and ⌘Q to the application PID and inspected the browser window captures. The address editor is inline and the tab overview is a native list. Neither the animated search panel nor thumbnail grid has reached reference appearance yet.
