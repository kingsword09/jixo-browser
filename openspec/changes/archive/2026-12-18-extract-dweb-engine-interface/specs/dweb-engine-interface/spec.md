# dweb-engine-interface Specification

## Purpose

Define the engine-neutral DWebEngine contracts, runtime capability descriptors, and platform-independent JavaScript, MessagePort, Profile, and Local Resource core layers shared across CEF and future WebView adapters.

## ADDED Requirements

### Requirement: Report runtime engine capabilities explicitly

Each web engine adapter SHALL expose an `EngineCapabilities` value describing its supported runtime features (document-start scripts, async JavaScript evaluation, binary MessagePort transport, virtual HTTPS module origins, persistent profiles, private sessions, download control, offscreen rendering, and shared buffers). Core and UI layers SHALL inspect `EngineCapabilities` rather than branching on operating system or engine names.

#### Scenario: Inspect CEF desktop baseline capabilities

- **WHEN** the host queries capabilities from the CEF engine adapter
- **THEN** the descriptor reports support for document-start scripts, async JavaScript evaluation, virtual HTTPS module origins, persistent profiles, private sessions, and download control, while reporting shared buffers according to actual runtime support

### Requirement: Decouple document-scoped JavaScript and MessagePort orchestration from engine types

The core layer SHALL provide an engine-neutral `DocumentLifecycle`, a `ScriptEngine` contract covering document-start installation, awaited expression evaluation, and opaque per-document object retention/invocation/release, and a generic `PortBridge` implementing scoped MessagePort channel creation, transfer, read, close, and disposal on top of `ScriptEngine`.

#### Scenario: Enforce document generation and view closure without a live browser engine

- **WHEN** a `PortBridge` operates against a mock `ScriptEngine` and the document generation advances or the view closes
- **THEN** pending and subsequent port operations fail with `"Document replaced"` or `"View closed"`, and dropping a stale bridge does not release objects belonging to a newer document

#### Scenario: Preserve CEF JavaScript and MessagePort behavior

- **WHEN** the macOS or Windows CEF host executes document-start scripts, concurrent awaited expressions, or nested binary MessagePort exchanges through the shared CEF adapter
- **THEN** deferred UI-thread delivery, timeout errors, agent-detach cancellation, and opaque renderer object disposal behave identically to the pre-refactor CEF baseline

### Requirement: Separate profile session core logic from engine storage contexts

The core layer SHALL own profile session metadata, library storage selection (persistent directory vs in-memory private session), module registry initialization, application origin ownership, DWeb link parsing, bundle origin reservation planning, and pending-profile open coalescing, leaving engine adapters responsible only for binding native storage contexts and scheme handlers.

#### Scenario: Plan profile origin reservations for normal, application, and private profiles

- **WHEN** a profile session is planned for the launch profile, an installed application profile, or a private session
- **THEN** every known application host is reserved in every profile, only the owning application profile receives the verified bundle assets, and only the launch profile enables desktop and management services

#### Scenario: Coalesce concurrent profile initialization requests

- **WHEN** multiple URLs are requested for a profile whose native context is still initializing
- **THEN** the core pending-profile queue coalesces them under one pending context and drains all queued URLs in order once ready

### Requirement: Centralize local resource response and navigation classification rules

The core layer SHALL synthesize HTTP status codes, Content-Type/charset headers, byte-range headers, and security/CSP headers for local library, module, Desk, and verified bundle responses, normalize `Range` and `If-Range` request headers, and classify top-level navigation requests into engine-neutral `NavigationDecision` outcomes.

#### Scenario: Synthesize local bundle and internal page responses

- **WHEN** the core local responder handles a verified bundle request with `Range` or `If-Range`, an unowned application origin, a module/Desk request, or a library page request
- **THEN** it produces the exact status code, headers (`Content-Type`, `Content-Security-Policy`, `Accept-Ranges`, `Content-Range`, `Cache-Control`, `X-Content-Type-Options`, `Cross-Origin-Resource-Policy`, `Referrer-Policy`), and body slice required by the browser specifications

#### Scenario: Classify intercepted navigation requests without engine dependencies

- **WHEN** a top-level request targets a manager action URL, a `dweb:` link, an external URL from an application profile, or a local library origin URL
- **THEN** the core classifier returns the deterministic `NavigationDecision` distinguishing allowed loads, cancelled requests, manager/library actions, DWeb links, and external browser handoffs
