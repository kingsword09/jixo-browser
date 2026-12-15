## Context

Follow the expression and result behavior of DWebView.kt and DWebViewEngine.desktop.kt in next/kmp/dwebview. The desktop implementation returns String(JSON.stringify(await expression)) for a successful evaluation and reports exceptions to the caller.

## Decisions

Use a lazy per-view CEF DevTools observer for host-initiated requests. A scripted view starts blank. Register Page.addScriptToEvaluateOnNewDocument and wait for acknowledgement before loading its first destination. Only top-level documents execute the supplied initialization code. Await expressions with Runtime.evaluate and return by value. Consume result bytes during the callback and move the completion onto the next UI turn. Route responses by ID and discard duplicates. Fail pending work when the agent disconnects, the tab closes or a bounded wait expires.

## Verification

Use a local fixture whose first inline script must see the injected value. Repeat on another document. Check structured values, rejection, syntax errors, undefined, request ordering and cancellation without using an external debugging port.

## Ordering discovered during acceptance

The first CEF 156 run acknowledged the script identifier but the page's first inline script observed no initialization. Enabling the Page domain and awaiting acknowledgement before registering the script resolved it. This order is enforced by the host. A separate test submits an expression that resolves after its own deadline and before another request settles, and checks that exactly one result per request is delivered. Timeout ends the host's wait. It does not abort side effects already executing in the page.

The initialization script is host-supplied. Its lifetime is the view, including subsequent top-level navigations. It provides no API to execute native commands. The local acceptance fixture is currently the caller of the scripted-view constructor. Module-specific trust and capability routing require their own integration.

## Intel Mac result

On 2026-12-15 the release bundle passed three consecutive JavaScript flows and the separate sandbox, navigation, download and profile flows. All 15 Rust unit tests, locked checks, formatting and Clippy passed. The two documents were requested exactly once and the child frame did not receive the initializer.
