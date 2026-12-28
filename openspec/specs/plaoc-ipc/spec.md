# plaoc-ipc Specification

## Purpose

Define how installed Dweb applications grant access to online services, exchange requests and events, and read leased binary data through a browser-managed channel.

## Requirements

### Requirement: Scope online services to consenting installed documents
The browser SHALL bind both endpoints to installed identities, package digests, revision profiles, a common browser profile and current main-frame generations. It SHALL require bilateral service grants, show them in install review and deny unauthorized and unavailable peers uniformly.

#### Scenario: Ineligible context
- **WHEN** a preview, private session, child frame or ordinary site loads
- **THEN** the host grants no IPC endpoint

#### Scenario: Lost document
- **WHEN** either document navigates, terminates, closes or loses its installation
- **THEN** its services and associated channels, requests and leases are revoked

### Requirement: Deliver bounded native messages
The broker SHALL correlate calls, replies and events over versioned, sequenced native messages with bounded lengths, deadlines and credits. Existing MessagePort behavior SHALL remain available independently.

#### Scenario: Cancel or expire
- **WHEN** a request is aborted or times out
- **THEN** the service receives cancellation, credit returns and late replies cannot resolve another request

#### Scenario: Malformed or excessive input
- **WHEN** a frame is out of sequence, malformed, oversized or beyond a channel quota
- **THEN** the host rejects it before dispatch to a peer

### Requirement: Pull immutable data from leased descriptors
Stream-authorized services SHALL publish bounded checksummed data by reference. Each read SHALL verify its owner, channel, lease and range. Engine capabilities SHALL govern transport selection with shared memory disabled unless separately supported and authorized.

#### Scenario: Read a partial stream
- **WHEN** the receiver selects a byte interval and consumes a ReadableStream
- **THEN** the broker supplies bounded binary pieces within that interval and returns storage credit on completion

#### Scenario: Expired or cancelled stream
- **WHEN** the recipient releases a descriptor, cancels the stream or outlives its lease
- **THEN** subsequent reads fail and the segment is reclaimed
