## Why

PLAOC applications run in independent CEF documents and currently have no
first-class, permission-aware application-to-application channel. The existing
DWebView MessagePort path is useful for compatibility, but binary payloads are
encoded through Base64 and JSON and are not suitable for large files, media or
high-frequency data.

## What Changes

- Propose a Rust IPC Broker for PLAOC request/response, events, cancellation and
  lifecycle management.
- Bind every capability to module identity, install digest, profile and document
  generation.
- Add a tiered data plane using compact control messages, BlobRef streams and a
  future shared-memory Ring Buffer extension.
- Define engine adapters for CEF, WebView2, WKWebView and Android WebView,
  including runtime feature detection and safe fallbacks.
- Define flow control, quotas, lease expiry, crash cleanup and stable errors.
- Keep the current DWebView MessagePort as a compatibility surface while moving
  large payloads away from Base64 and DevTools JSON.
- Record the full proposal in `docs/rfcs/plaoc-ipc.md` and track its review in
  the linked [GitHub RFC issue](https://github.com/kingsword09/jixo-browser/issues/1).

## Capabilities

### New Capabilities

- `plaoc-ipc` defines authenticated inter-application channels, capability
  leases, BlobRef data transfer and shared-memory extension points.

### Modified Capabilities

- `dwebview-message-ports` keeps its document-scoped compatibility contract and
  gains a migration boundary for application IPC.

## Impact

This change is a proposal and architecture checkpoint. It does not yet expose
the production JavaScript API or claim strict JavaScript zero-copy. The first
implementation should start with the Broker and small control messages, then
add BlobRef streams, and only then evaluate shared memory against measured
media workloads. CEF, WebView2, WKWebView and Android WebView must share the
same protocol and security semantics while using engine-specific adapters.
