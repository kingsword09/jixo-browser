## Reference and boundaries

JmmNMM.kt registers jmm.browser.dweb as an application, service and hub-service. It provides isInstalled and a detail request that opens a view. Use the upstream Chinese title 安装管理 and its MIT-licensed SVG. Browser navigation to the detail alias opens the details in the current tab. The CEF resource handler only serves the local list, details and status. An open link uses the existing native DWeb launch path after a real user click. Do not advertise the network install deep link until a network distribution flow is supported.

Only the ordinary profile sees all installations. An application can see its own installation. A private session or preview must not inherit records from the ordinary session. Display only static public fields with escaping, use local styles and avoid external images and scripts. The internal manager is excluded from browser history.

## Verification

Check JSON results, invalid methods and identifiers, escaping, module routing, the empty state and activation. Run the real browser against installed and preview fixtures, include private sessions, and check the resulting history database.

## Intel Mac results

The signed application passed 29 Rust tests and the locked build, formatting and Clippy checks. Both fixture generators passed the preview and stored flows, in addition to the six existing CEF regression flows. The stored flow now covers 27 stages including a real click on a list row and the detail page's open action. It verifies the live application browser identifier and tab count, size and hash from the selected package, and blocked write requests. The private manager remained empty even with two installed applications. Preview sessions returned false for isInstalled. The ordinary library contained no visit to JMM.

The window captures in docs/evidence/macos-x64-jmm-list.png and macos-x64-jmm-detail.png were taken during the @plaoc/cli 0.8.3 flow. Two different application IDs deliberately share a display name. The screenshots show the local Rust implementation on macOS 13.7.8 and do not constitute a visual match to every KMP layout.
