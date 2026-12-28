## Decisions

CEF 156 provides SharedProcessMessageBuilder. Build invalidates the builder. The browser retains a SharedMemoryRegion from the built message and sends that message to the authenticated consumer main frame. The renderer retains its own region. Native control packets carry a document nonce, channel and publication sequence. Neither raw pointers nor OS mapping names reach JavaScript. Named POSIX and Windows mappings are restricted to independent native process tests.

The browser is the only producer. A module must opt in at open and both installations must grant stream and shared-memory for the exact peer and service. A round trip consuming a probe slot and returning its challenge proves both mappings are live before reporting native availability. Failed setup or missing acknowledgement retains BlobRef. Uploads and immutable random-access storage retain the existing broker contract. Stream reads and binary events can use this ring. V8 receives a private copy even on runtimes supporting external buffers.

Each of at most eight channels owns sixteen 256 KiB slots. Atomic words allow safe snapshots across the trust boundary. Cache-line aligned positions, lengths, flags, generation and sequence are checked before consumption. Native callers may reject, wait with a deadline or drop the oldest media frame. Reliable traffic never drops and the UI never waits. A stalled consumer, revocation or process loss retires the region. A later channel always receives fresh storage.

The Windows bootstrap may relaunch the browser with a new process ID. Validate the CEF ABI before passing an application to CEF, restrict the renderer bridge to the renderer process type, and track completion of the isolated profile after the handoff.

For each reliable event, keep the provider's publication ID and credit until the client acknowledges receipt. Resolve the producer promise after releasing credit. Expire channels with unacknowledged events after five seconds. The native ring and binary fallback use the same credit and acknowledgement path.

The Windows desktop acceptance listener must remain interruptible after the browser exits. Use an asynchronous accept with bounded waits so the parent can stop the job and the job can close its listener before IPC acceptance. Simulate a lost mapping acknowledgement in the isolated acceptance run. Verify that the probe times out, releases the mapping and does not send any application data through that region.
