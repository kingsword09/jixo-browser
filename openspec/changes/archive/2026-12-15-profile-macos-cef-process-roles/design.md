## Design

Group the measured CEF children by their process type and utility subtype. In the first diagnostic runs, macOS reported the identical executable name Fde2e Browser Helper for three separate child processes. The observed arguments identified GPU, network and storage service roles. The number of renderer processes also exceeded the tab count by one. Count those processes from samples rather than assuming one per tab. Keep a separate bucket for otherwise unidentified helpers. The GPU helper reports CPU time and macOS process memory only. No GPU execution counter is available through this interface. Preserve the existing total before grouping and check aggregate raw CPU times, footprint and RSS on every observation. Use PID plus start time for internal tracking and omit local paths and PIDs in persisted output. Compare the host digest with the engine reports.

## Verification

Exercise the sampler with synthetic process sets, including a role change and PID reuse, and with three real runs each at one, five and ten foreground plus background tab totals on Intel macOS.

Four synthetic checks and nine signed-product runs passed on Intel macOS 13.7.8. The measured 9297416 executable and CEF hashes match all three compatibility files. The 347.51 MiB distribution contains a 338.51 MiB framework and 2.12 MiB host. The median idle process-tree footprints were 159.27, 275.73 and 418.05 MiB. All 18 phases reconciled process counts and CPU counters by role. The raw samples and limitations appear in docs/macos-browser-performance.md. These figures predate independent application windows.
