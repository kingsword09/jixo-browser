# Windows startup and white-screen diagnostics

Set `FDE2E_STARTUP_TRACE=1` before starting the Windows executable to write `startup-trace.jsonl` inside the selected `--data-dir`. Tracing is off by default, does not include page bodies, and removes URL credentials, queries, and fragments. Use a fresh profile when comparing launches.

The trace records CEF initialization and process restart, the UI thread's message-pump schedule/work, host task posting/execution, local module resource responses, main-frame loading and errors, renderer termination, NSH viewport placement, CEF child HWND geometry, and sampled native paint dispatch. A paint-dispatch event confirms only that Windows dispatched the message; it does not claim that pixels reached the display.

## Root cause

The Windows host relied on `on_schedule_message_pump_work` to schedule every CEF turn. The first `do_message_loop_work()` could return without CEF immediately requesting another turn, leaving accepted UI tasks queued and preventing the initial `https://desk.browser.dweb/` request from reaching its scheme handler. The trace showed shell and viewport setup succeeding, followed by a loading state with no resource request or load completion. Repeatedly waking the pump allowed queued CEF UI tasks to run.

The macOS host already runs a 30Hz pump heartbeat. Windows now schedules the same 33ms upper-bound timer after an idle CEF pump turn. A CEF-requested earlier timer or immediate dispatch takes precedence. Shutdown still stops the shared pump and cancels the Windows timer before CEF shutdown.

## Reproduction

From PowerShell, set the trace switch and launch with a separate profile:

```powershell
$env:FDE2E_STARTUP_TRACE = '1'
& '.\dist\Fde2e Browser Windows x64\Fde2e Browser.exe' '--data-dir=C:\temp\fde2e-trace'
```

After startup, inspect `C:\temp\fde2e-trace\startup-trace.jsonl`. A working first load includes `pump.heartbeat`, `resource.module.request`, `resource.prepared`, `resource.open`, `page.load.start`, and `page.load.end` events. `FDE2E_CEF_DISABLE_GPU=1` remains available as a separate graphics-path comparison.

## Verification results

The corrected Windows package completed the Desk DOM, icon and search checks, five independent application windows, native taskbar switching, workspace restoration, minimized-window restoration, application closing, taskbar folding, single-instance relaunch, and clean CEF shutdown in `scripts/test-windows-windows.ps1`. Two final runs passed with startup tracing disabled. The ordinary fresh-profile launch also rendered Desk on screen and returned HTTP 200 for the main document and its bundled assets.

The pinned nightly passed all 77 unit tests, formatting, strict Clippy (`cargo clippy --locked --all-targets -- -D warnings`), strict OpenSpec validation, and all-target checks for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`. macOS was cross-checked only; its GUI acceptance was not run on this Windows machine.

The first regression runs also exposed stale taskbar footer reports after fold/expand and duplicate acceptance poll chains. Native pointer targets now wait for geometry matching the current viewport. Desk tile input uses the actual CEF client-to-CSS size ratio and `ClientToScreen`, verifies that the pointer target belongs to the expected CEF child, and injects only native OS pointer input. Script replies no longer create additional periodic poll chains. Unused address-bridge fields were removed and macOS-only helpers are target-gated, so strict Windows Clippy needs no lint suppression.
