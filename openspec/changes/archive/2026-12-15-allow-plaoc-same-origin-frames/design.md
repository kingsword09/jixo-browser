## Design

The [reference controller](https://github.com/BioforestChain/dweb_browser/blob/c3ea988e886b1944ade56017cb9bfc6a48862033/next/kmp/browser/src/commonMain/kotlin/org/dweb_browser/browser/mwebview/MultiWebViewController.kt#L128-L139) explicitly delegates subframe origin rules to the web platform. Change the verified www asset policy to frame-ancestors 'self'. This limits every ancestor to the application's own origin. Keep object-src 'none', same-origin resource policy and separate application profiles. The reference permits more possibilities through app-specific server configuration, which remains outstanding.

## Verification plan

Run a real embedded app document that reads its parent origin's marker. Run an opaque sandboxed intermediate frame with a working child control and the same application document. Require a live control and completion signal and reject any payload from a prohibited embedding. Verify the header, guard the internal page policy and replay the offline CSP check and the complete browser suite.

## Intel Mac results

Before the change the new child fixture timed out with sameOrigin false, control true and blocked true. After the change all three assertions were true, including in the persistent installation and the CLI package. The manager retained frame-ancestors 'none'. On macOS 13.7.8 x86_64, 33 library tests, formatting, locked all-target checks, Clippy, packaging, the 12 existing GUI flows, two packaged compatibility flows and the two complete loopback rounds passed their harness checks. Raw data and limitations are in docs/macos-engine-acceptance.md. The previous 576/588 became 579/588 on both application paths. All 425 detection values agreed across four runs. Codec failures and direct WebRTC timeout remain visible.
