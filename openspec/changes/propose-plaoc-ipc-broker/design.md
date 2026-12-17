## Design

### Broker boundary

The Rust Browser Process owns the IPC Broker. CEF renderer adapters can submit
only versioned envelopes. The broker resolves the sender's module, install
digest, profile and document generation before checking the target service and
capability. No renderer receives another renderer's CEF or V8 object.

### Transport tiers

Small request and response data uses a CEF native process-message adapter with a
compact encoding. BlobRef carries an immutable segment identifier, offset,
length, generation, checksum and content type. The segment is read through an
internal resource or mapped file path that never exposes an absolute host path.
High-frequency data may use a single-producer, single-consumer shared-memory
Ring Buffer with sequence numbers, credits and generation checks.

CEF's public process-message API exposes argument-list and shared-memory-region
read paths as alternative message representations. The first implementation
must not depend on a public constructor for arbitrary shared-memory messages.
The strict JavaScript ArrayBuffer zero-copy path requires a separate CEF/V8
experiment because backing-store ownership, sandboxing and renderer handle
lifetime are independent concerns.

### WebView engine adapters

The protocol is engine-neutral and the native bridge is replaceable. CEF uses
its renderer extension or process-message path. WebView2 uses web messages and
can use `CoreWebView2SharedBuffer` when the runtime supports it. WKWebView uses
`WKScriptMessageHandler` for control and `WKURLSchemeHandler` for incremental
BlobRef reads because the public script bridge has no WebView2-style shared
ArrayBuffer API. Android WebView uses AndroidX `WebMessageCompat` and runtime
feature detection for ArrayBuffer, while Android `SharedMemory` is reserved for
native mappings that are exposed through a controlled adapter.

Each adapter reports `EngineCapabilities` at runtime. Unsupported features
fall back in this order: shared buffer, BlobRef stream, transferable or binary
message, compact control message. The Rust broker never infers capability from
the platform name alone.

### Lifecycle and security

Connections are revoked on navigation, window close, profile destruction,
uninstall and install-digest changes. Capability tokens include sender,
receiver, service, rights, profile, document generation and expiry. Quotas
cover message size, in-flight bytes, concurrent requests and deadlines.

### Compatibility

The existing MessagePort API remains available for host-to-document flows. A
future adapter can implement the same request surface over the broker, while
large data uses BlobRef instead of embedding bytes in JSON. This avoids a
flag-day change for existing PLAOC bundles.

### Verification plan

The implementation change should add deterministic Rust tests for identity,
capability validation, replay and lease expiry. The macOS acceptance flow
should cover two installed applications, request/response, events, cancellation,
navigation invalidation, profile isolation, large BlobRef reads, interrupted
consumption and clean process shutdown. A later shared-memory change should add
throughput, latency, allocation, RSS and crash-recovery measurements.
