## ADDED Requirements

### Requirement: Authenticate an application channel

The host SHALL bind each PLAOC IPC channel to the sender module, installation
digest, profile, document generation, target module and granted capability.

#### Scenario: Reject a stale channel

- **WHEN** a page navigates, an application is upgraded or its profile closes
- **THEN** requests using the previous channel fail without reaching the target

#### Scenario: Reject an unauthorized target

- **WHEN** an application requests a service absent from its granted capability
- **THEN** the broker returns a stable permission error without revealing target data

### Requirement: Route bounded control messages

The host SHALL route versioned request/response and event messages with request
IDs, deadlines, cancellation and per-channel quotas.

#### Scenario: Cancel an in-flight request

- **WHEN** the sender aborts a request before completion
- **THEN** the broker cancels the operation and delivers no late success to the sender

#### Scenario: Exceed a quota

- **WHEN** a sender exceeds message size, concurrent request or in-flight byte limits
- **THEN** the broker rejects the operation before allocating unbounded memory

### Requirement: Transfer large data by reference

The host SHALL provide an immutable, checksummed BlobRef or equivalent stream
descriptor for large application data without embedding the complete payload in
the control message.

#### Scenario: Read a released blob

- **WHEN** a receiver reads after the lease expires or the sender releases the blob
- **THEN** the read fails and no stale segment is exposed

#### Scenario: Abort a stream

- **WHEN** a receiver cancels a large data stream
- **THEN** the broker stops producing data and releases the associated quota

### Requirement: Isolate the compatibility transport

The host SHALL preserve document-scoped DWebView MessagePort behavior while
preventing its Base64 or DevTools JSON payload path from becoming the required
transport for large inter-application data.

#### Scenario: Use a legacy MessagePort

- **WHEN** an existing application uses a document-scoped MessagePort
- **THEN** text, binary and transferred-port semantics remain valid within that document

#### Scenario: Request high-volume data

- **WHEN** an application requests a stream above the control-message threshold
- **THEN** the broker selects a reference or streaming transport instead of an embedded Base64 payload

### Requirement: Adapt to the selected WebView engine

The host SHALL expose one protocol and security model through engine-specific
adapters for CEF, WebView2, WKWebView and Android WebView. Each adapter SHALL
report runtime capabilities and SHALL provide a safe fallback when an engine
does not support a requested binary or shared-memory feature.

#### Scenario: Use an engine shared buffer

- **WHEN** the WebView runtime reports a supported shared-buffer capability and
  the capability token grants shared memory
- **THEN** the broker may use the engine shared-buffer path with an explicit
  read/write mode and release acknowledgement

#### Scenario: Fall back on WKWebView or an older Android WebView

- **WHEN** the selected engine lacks a public shared-buffer or ArrayBuffer
  bridge for the requested operation
- **THEN** the broker uses BlobRef streaming or a bounded binary message and
  preserves the same identity, permission, lease and quota checks
