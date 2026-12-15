## Reference

The source of truth is DnsNMM.kt, CommonAppManifest.kt, MicroModuleManifest.kt and MICRO_MODULE_CATEGORY.kt under next/kmp/core, plus BrowserNMM.kt. Mirror the ID, name, category and deep-link fields for the two implemented modules. Report only the transport formats implemented by this host.

## Decisions

Use an immutable built-in registry shared by host requests and the CEF IO thread. Match scheme and authority exactly so that dweb://open does not capture dweb://openinbrowser. Map trusted file://dns.std.dweb GET requests to a local HTTPS handler with no file access. Expose read-only GET queries and a script-free listing. Keep open actions on the UI thread with the same main-frame checks as the browser deep links. No cross-origin reading of module data. Dynamic installs, runtime shutdown, IPC observations and general network proxying are separate capabilities.

## Verification

Check exact ownership, lookup misses, category search and bad input with Rust tests. Visit the module page in the packaged app, make same-origin fetch requests, check methods and status codes, reject a cross-origin read, click Open and inspect disk history after exit.

## Intel Mac result

On macOS 13.7.8, the first integration attempt exposed a difference between CEF MIME metadata and Fetch-visible headers. The handler now sends an explicit Content-Type header. Both packaged seven-step runs passed. The actual HTTPS page observed a secure context, correct JSON headers and manifests, null on a miss, 400 for a missing parameter, 405 for POST and 404 for an attempted read-only open action. The independent loopback origin could not read the service. The browser link opened a new home tab, the directory also loaded privately and only the original loopback URL appeared in the normal history. All 21 library tests, locked checks, Clippy, signed packaging, sandbox, route, profile, JavaScript and navigation flows passed. Process teardown occasionally logged task_policy_set diagnostics.
