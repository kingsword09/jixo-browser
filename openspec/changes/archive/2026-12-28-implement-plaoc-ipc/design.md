## Decisions

The browser owns each installed app identity. Bind the parent profile, revision-specific app profile, package digest, browser and current main document to an endpoint. Check origin and frame in both processes. Navigation, renderer loss, close and installation changes revoke channels. Only live documents can serve, including hidden windows.

The caller declares ipc:target.demo.dweb:media.read and the provider declares ipc-accept:client.demo.dweb:media.read in dweb_permissions. Both append :stream for streams. No discovery, native handles, shared memory or raw write access. The manager shows grants before confirmation.

Use versioned CEF process messages with bounded fields and raw binary bodies. Install dweb.ipc in eligible main V8 contexts. Provide open, serve, request, subscribe, openStream, AbortSignal and close. The broker hashes bounded pieces incrementally. Only committed references can be read. Each pull specifies an offset and length and returns one binary piece. Completion, abort, timeout or loss of a peer returns credit.

Keep the macOS helper sandbox initialization before loading the CEF framework and renderer module. Windows uses the shared renderer through the existing subprocess dispatch. Use explicit negotiated capabilities for transport choices. WebView2 must probe SharedBuffer, WKWebView can deliver incremental scheme data and Android WebView must probe AndroidX binary support. Shared JS backing stores require separate sandbox and lifetime measurements.

## Acceptance

The macOS arm64 package installed photos.demo.dweb and editor.demo.dweb from generated ZIPs, then used their stored revisions after deleting the source archives. Ordinary pages and child frames had no bridge. The two applications exercised requests, events, cancellation, timeout, a disallowed service, bounded binary echo, checksum verification, a range crossing part boundaries, stream cancellation, explicit closure and provider navigation. The compatibility MessagePort, sandbox, profiles, installed bundle and manager regressions passed.

A sample of 100 echoes produced 0.1 / 0.2 / 0.2 ms at p50, p95 and p99. Payload rates at 1 KiB and 64 KiB were 3.26 and 125 MiB/s for binary echo. End-to-end stream rates at 1 MiB, 16 MiB and 256 MiB were 116.28, 158.73 and 214.71 MiB/s. The committed payload reached 256 MiB and returned to zero on release. A producer can supply a ReadableStream, but the receiver starts after commit. The broker retains the payload in bounded pieces for the lease duration. Shared memory and zero-copy delivery remain outside this implementation.

The locked suite passed 97 tests. Formatting, Clippy and macOS arm64 and x64 target checks passed. Windows x64 cross compilation stopped in zstd-sys because the MSVC C headers were missing. Windows runtime acceptance was unavailable.
