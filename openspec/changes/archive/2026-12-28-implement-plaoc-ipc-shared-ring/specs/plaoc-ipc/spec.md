## ADDED Requirements

### Requirement: Negotiate a permission-gated shared ring

The host SHALL expose a shared ring only when both installed endpoints explicitly grant shared-memory permission and the selected runtime passes its sandbox and mapping probe. The mapping capability SHALL be scoped to one channel, generation, profile and lease. Its name, address and host path SHALL not be exposed to page JavaScript.

#### Scenario: Unsupported mapping
- **WHEN** a runtime cannot create or open the mapping in its sandbox
- **THEN** IPC remains usable through BlobRef and no shared-memory capability is reported

#### Scenario: Unrelated page requests a mapping
- **WHEN** an ordinary site, preview, child frame, private profile or ungranted Dweb app requests a ring
- **THEN** the host rejects it without creating a mapping

### Requirement: Bound ring publication and reclamation

The ring SHALL use generation-checked single-producer and single-consumer publication, bounded slots and explicit backpressure. It SHALL reclaim slots and mappings on acknowledgement, close, expiry, navigation or process termination.

#### Scenario: Consumer falls behind
- **WHEN** all ring slots are occupied
- **THEN** the producer receives a bounded backpressure result without overwriting unread data

#### Scenario: Stale mapping access
- **WHEN** a process reads or writes after its channel generation is revoked
- **THEN** the host rejects the operation and does not expose data from a later generation

### Requirement: Preserve reliable data during overload

The native ring SHALL offer rejection, bounded waiting and oldest-frame eviction for disposable media. The browser SHALL never block its UI or discard a reliable response. A stalled consumer SHALL lose its lease.

#### Scenario: Media consumer recovers
- **WHEN** the producer explicitly permits eviction and every slot holds disposable media
- **THEN** the oldest frame can be skipped and the consumer observes the next published sequence

#### Scenario: Reliable consumer stalls
- **WHEN** an unread reliable slot exceeds the consumer deadline
- **THEN** the broker revokes the channel and releases its mapping

### Requirement: Initialize the renderer bridge in the correct process

The Windows CEF adapter SHALL validate the pinned API hash before dispatching processes and register the IPC renderer application only in renderer processes. GPU and utility processes SHALL run with the default CEF handlers and the supplied sandbox information.

#### Scenario: Launch through the Windows bootstrap
- **WHEN** the launcher hands off to a non-elevated browser process
- **THEN** acceptance follows that browser through sandboxed page execution and clean shutdown

#### Scenario: Renderer terminates with an open stream
- **WHEN** a consumer renderer terminates with an outstanding request and unread data
- **THEN** the broker releases the mapping and stored bytes, the provider observes cancellation and the replacement document negotiates a fresh channel

### Requirement: Return event credit on consumption

The broker SHALL resolve the producer's event publication only when its recipient acknowledges that event on the same channel. A closed channel SHALL reject outstanding publications. The channel SHALL enforce its bounded event count and byte budget on both transports.

#### Scenario: Reliable frames on a slow consumer
- **WHEN** a service awaits successive binary events while the receiver is busy
- **THEN** its next publication waits for credit and the receiver observes the original frame order with or without a ring

### Requirement: Recover from an unacknowledged mapping offer

The browser SHALL expire an unconfirmed mapping after the probe deadline, release both sides of the mapping and keep the ordinary stream channel usable. The desktop test harness SHALL release the loopback fixture when the browser closes.

#### Scenario: Probe confirmation goes missing
- **WHEN** a renderer consumes the challenge but the broker receives no confirmation before the deadline
- **THEN** no payload is published to the ring, the channel reports shared memory as disabled and the receiver can read the same data using BlobRef

#### Scenario: Desktop acceptance completes
- **WHEN** the last browser closes while the loopback fixture waits for a request
- **THEN** the test process can exit and launch the next acceptance without another HTTP request
