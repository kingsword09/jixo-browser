## Context

Follow DWebView.desktop.kt, messagePort/DWebMessagePort.desktop.kt and setupWebMessagePicker.kt in the reference. The page should receive real MessagePort objects and its messages must reach Rust.

## Decisions

Keep a renderer object by opaque CEF protocol identifier. The object holds real ports in a closure. Rust wraps the small integer handles in a scope so callers cannot inadvertently mix channels from different documents. Structured JSON encodes arguments and Base64 carries binary data over the JSON protocol, preserving zero bytes and typed-array offsets. Page and MessagePort transfers use the web platform's native transfer list. A successfully transferred handle is consumed. A new document invalidates the old object. Rust never interpolates unescaped page text into script source.

## Verification

Use a loopback page which receives a port, returns a Unicode message with a second port and replies with a binary subarray. Send bytes from Rust, compare the page's acknowledgement, check queued message order, closed and transferred handles, and stale handles after navigation. Record any transport or lifecycle limitations.

## Lifetime and limitations

The host uses a lazy CEF Runtime.evaluate reference to a renderer object and Runtime.callFunctionOn for individual operations. No object is stored as a window property. A main-frame document generation invalidates the old handles. When a live document's last host reference is released, the adapter disposes the remaining local ports before releasing the remote object. A transferred port is owned by its recipient.

The JSON transport makes additional copies. This change does not claim zero-copy performance. Each port supports one pending read, with an eight-second renderer deadline and a ten-second host deadline. A port with unread messages already held by the adapter cannot be transferred until drained. Window delivery requires a non-opaque origin. The API is exercised by a controlled host fixture. Installed application routing and IPC framing remain separate work.

## Intel Mac result

Three consecutive release-bundle runs passed Unicode channel transfer, queued message ordering, nested port transfer, all 65,539 bytes of a padded subarray, an ArrayBuffer transferred from the page, binary window delivery and rejection of transferred, closed and previous-document handles. The Rust suite passed 17 tests. Locked checks, Clippy, fresh signing, sandbox, browser navigation, downloads and profile tests passed. The profile shutdown emitted two process-policy diagnostics and exited normally.
