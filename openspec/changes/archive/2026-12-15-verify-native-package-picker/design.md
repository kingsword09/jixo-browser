## Approach

Provide a mode in the existing disposable manager test that shows an actual chooser for every selection. Direct the panel to the temporary fixture directory. Scope every automation operation to the test application and the expected filename. Require the real CEF callback to return the canonical fixture path. Keep the ordinary deterministic test independent of any UI automation permissions.

## Verification

Run a cancellation, two independent selections of the initial package and one of the updated package. Verify that a cancelled review does not install the app and that confirm, activation, upgrade, removal and private restrictions all still work.

## Intel Mac results

Two consecutive native runs on the same freshly packaged application passed on macOS 13.7.8 x86_64. Each run opened four genuine panels, cancelled the first, selected the initial manifest twice and selected the update once. CEF returned all six expected canonical selections. The test clicked through the original 21-stage workflow in each run, launched both versions, checked the two distinct site-data locations and verified the empty installation table and absence of internal history entries after removal. Neither native run entered the simulated selection path.

The helper uses the process-specific macOS Accessibility tree and the Open panel's column list. On this Mac setting a name on NSOpenPanel or sending keys did not select the intended file. AXOpen on the matched text item did deliver it, sometimes returning an AX error as the item disappeared. Success is determined from the actual CEF result and subsequent review, not the return code of AXOpen. The helper uses the existing Accessibility grant without requesting a new one. Other panel layouts remain untested.

The deterministic manager test, all ten other browser and package scenarios, 31 Rust tests, locked checks, Clippy, formatting and local bundle signing also passed. There were intermittent task_policy_set and CATransaction logs with successful process exit.
