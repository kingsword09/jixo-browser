## 1. RFC review

- [x] 1.1 Create and link the GitHub RFC issue.
- [ ] 1.2 Resolve Manifest permission shape and background-connection policy.
- [ ] 1.3 Resolve the CEF version and Sandbox constraints for native process messages.

## 2. Broker implementation

- [ ] 2.1 Add Rust IPC identity, capability, connection and lease types.
- [ ] 2.2 Add request/response, event, cancellation, timeout and stable error routing.
- [ ] 2.3 Add CEF renderer-to-Browser-Process control-message adapters.
- [ ] 2.4 Preserve the existing document-scoped MessagePort compatibility path.
- [ ] 2.5 Define the engine-neutral adapter and runtime capability matrix.
- [ ] 2.6 Add WebView2, WKWebView and Android WebView adapter design notes and fallback tests.

## 3. Data plane

- [ ] 3.1 Add immutable BlobRef segments with checksum, quotas and release leases.
- [ ] 3.2 Add streaming and Range access without exposing host paths.
- [ ] 3.3 Benchmark Base64, native control messages and BlobRef at five payload sizes.
- [ ] 3.4 Prototype a shared-memory Ring Buffer behind an explicit capability.
- [ ] 3.5 Compare WebView2 SharedBuffer, WKWebView custom-scheme streaming and Android SharedMemory paths.

## 4. Security and acceptance

- [ ] 4.1 Test cross-module, cross-profile, stale-generation and expired-capability rejection.
- [ ] 4.2 Test navigation, close, uninstall, crash and renderer restart cleanup.
- [ ] 4.3 Add two-PLAOC macOS acceptance coverage and resource metrics.
- [ ] 4.4 Validate and archive this change only after review and implementation scope are accepted.
