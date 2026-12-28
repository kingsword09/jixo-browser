## 1. Core ring

- [x] 1.1 Validate the change and define the ring layout, generations, limits and feature gate.
- [x] 1.2 Implement shared SPSC ring publication, backpressure, close and stale generation checks.
- [x] 1.3 Add multi-thread and separate-process throughput, wraparound, cancellation and reuse tests.

## 2. CEF transport

- [x] 2.1 Use CEF shared regions with bilateral grants and a consumption probe. Restrict named mappings to native test processes.
- [x] 2.2 Exercise the ring from two installed Dweb applications without exposing mapping names to page code.
- [x] 2.3 Keep BlobRef fallback on failed capability probes and measure native versus page delivery.
- [x] 2.4 Verify that event acknowledgements release credit before the next awaited publication on either transport.

## 3. Acceptance

- [x] 3.1 Run macOS arm64 CEF acceptance and the signed-in Windows Rex desktop acceptance.
- [x] 3.2 Run locked Rust gates, format, Clippy, strict OpenSpec and macOS/Windows target checks.
- [x] 3.3 Verify Windows subprocess initialization, bootstrap handoff and clean CEF shutdown with the default GPU and sandbox settings.
- [x] 3.4 Terminate a fixture renderer with outstanding work and verify reclamation and successful reconnection.
- [x] 3.5 Ensure the Windows desktop fixture stops its listener after browser shutdown and the next IPC acceptance can start without manual intervention.
- [x] 3.6 Verify actual ring byte and slot counts, including media, and exercise a failed consumption probe with a working BlobRef fallback.
