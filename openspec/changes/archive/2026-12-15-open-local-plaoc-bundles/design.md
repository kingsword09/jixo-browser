## Reference

Use JmmAppInstallManifest.kt and MainServer.kt from the reference and the PLAOC files cli/bundle/index.ts, cli/helper/generator.ts and server/http-www-server.ts. The CLI uses a relative bundle_url, a byte count, the sha256: prefix followed by hex and a DEFLATE ZIP containing usr/www. The web server uses the www subdomain.

## Decisions

Read an explicitly selected local manifest and its adjacent ZIP before browser startup. Hold only verified regular web assets in a bounded in-memory map and never extract them to disk. The archive and expanded asset limits prevent a corrupt bundle from exhausting host memory. Reject unsafe names and symbolic links. Do not expose usr/server, manifest directories or unrecognized HTTP methods. Open a separate CEF context keyed by the module and profile. Unrelated browser views cannot resolve private assets through this host.

## Verification

Use a locally generated PLAOC-compatible ZIP and a clean acceptance directory. Check the first document, same-origin resources, a worker task, typed array transfer, secure context, cookies, local storage and module cache path. Verify invalid archives fail before web content is launched. Evaluate Service Worker behavior separately and record any gap.

## Intel Mac results

On macOS 13.7.8, the signed Rust application with official CEF 156.0.35 passed the default ZIP fixture and the same frontend packaged with the installed @plaoc/cli 0.8.3. Both runs verified a secure origin, exact binary bytes including a Unicode and space in the filename, an actual transferable ArrayBuffer round trip through a worker and MessagePort, and a response intercepted by an activated Service Worker. Two application tabs shared a cookie and local storage. The ordinary tab received HTTP 404 for the same address and saw neither the application markup nor either storage marker. The first experiment with no handler in the ordinary context led to a Chromium DNS error page. A local denial handler now reserves the application hostname without holding any asset reference.

Incorrect size and digest, an adjacent-directory escape, a reserved module ID, ZIP traversal and a ZIP symlink all failed before profile creation. Rust passed 23 unit tests plus formatting, locked checks and Clippy. The sandbox, module, routing, profile, JavaScript and navigation flows all passed after a fresh package build. Chromium occasionally logged task_policy_set warnings during shutdown. The test app exited normally.
