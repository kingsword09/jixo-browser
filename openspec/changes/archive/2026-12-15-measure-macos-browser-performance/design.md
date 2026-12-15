## Decisions

Open one, five or ten equal same-origin pages. Only the last page animates. Count startup from host launch to both the active document's second animation frame and all documents checking in. Hold the active page during a quiet phase, then time a checked JavaScript loop, animate 320 elements over 90 frame intervals, and require a clean exit. Keep a new profile for every run. Operating system file caches are uncontrolled.

Use macOS process resource counters to get physical footprint, RSS and cumulative user and kernel CPU time. Follow child processes recursively. For a future WKWebView build, account for attributed WebKit XPC services separately. Report CPU relative to one logical core. Distinguish the measured application distribution, embedded framework, archive and profile. This Mac does not stand in for a low-end machine.

## Verification

Run the release package three times at each tab count. Fail on incorrect page count, visibility, checksum, frame count, missing process data or abnormal exit. Keep raw timing samples and aggregated results.

## Verified result

The release application passed the renderer, 32-stage browser and 15-stage profile tests on the Intel Mac. The Rust suite passed 13 tests, Clippy and locked checks. All nine timing runs verified page count, visibility, script checksum, process counters, a constant 1100 by 652 CSS viewport at scale two, 90 frame intervals and clean exit. The measured package occupied 346.61 MiB before profile data. Median short-idle footprint grew from 159.46 to 419.24 MiB between one and ten tabs. Refer to docs/macos-browser-performance.md for scope and raw data. The WKWebView process attribution branch remains unverified until that product build exists.
