## Design

PLAOC's http-www-server.ts reads web assets in stream mode. Serve single byte ranges for the Rust host's already verified assets without making a second full copy. Represent the selected portion with a half-open range over shared bytes. HEAD has no body and reports the full representation length. Ignore multiple, invalid and unsupported range units. An If-Range request receives the full representation because this host has no validators. A valid but wholly unsatisfiable byte range receives 416 and the complete size.

## Interaction with CEF

The [CEF stream loader](https://github.com/chromiumembedded/cef/blob/8078/libcef/browser/net_service/stream_reader_url_loader.cc#L598-L652) asks for a seek and can fix a bounded request's length before the [resource handler](https://github.com/chromiumembedded/cef/blob/8078/libcef/browser/net_service/resource_handler_wrapper.cc#L498-L509) can supply the actual length. For a 262147-byte test asset, merely acknowledging the seek yielded Content-Length 537856 on a response containing two bytes.

Each matching request in the owning application context captures its Range before the stream loader runs. Remove that field from the downstream request and select the bytes in Rust. Keep the ordinary scheme factory for all other requests. A second origin and path check at lookup prevents access to other hosts and to the server tree. Network hosts continue to use CEF's own HTTP behavior. This does not change the archive's expansion budget or provide disk streaming.

## Verification

Use a deterministic binary larger than one CEF read buffer. Check headers and every returned byte through Fetch, as well as a real WebM frame after seeking on the local application origin. Cover preview and persistent paths, malformed packages and unauthorised profiles. Record details of the Intel Mac run.

On 2026-12-15 the signed x86_64 build on macOS 13.7.8 passed all 33 Rust library tests, formatting, locked all-target checks, Clippy with warnings denied, packaging and 12 application flows. The four combinations of preview or installed and Python ZIP or @plaoc/cli 0.8.3 reported identical results. All ten concurrent requests matched exact lengths, headers and bytes. A Service Worker read bytes 249 through 252 as [249, 250, 0, 1] with 206. A one-second 96 by 64 VP8 WebM seek from the first frame to 0.75 seconds changed 12,604 RGBA components on this GPU. Small in-memory media cannot establish long video streaming or memory consumption for large files. The remaining flows covered startup, modules, routing, profiles, JavaScript and ports, navigation and downloads, and both installation manager modes including native file selection.
