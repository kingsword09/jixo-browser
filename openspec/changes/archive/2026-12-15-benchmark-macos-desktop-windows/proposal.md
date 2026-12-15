## Why

A browser tab benchmark cannot establish the cost of the new launcher or running multiple applications in independent profiles. The Intel Mac needs a separate product measurement.

## What Changes

- Pause the isolated window acceptance flow at five verified states for a bounded measurement interval.
- Sample CPU, footprint, RSS and process roles for the signed application, including CEF helpers.
- Publish package sizes, measurements, assumptions and raw results for repeatable comparisons.

## Capabilities

### Modified Capabilities

- `browser-performance` gains a measurement for native application windows.

## Impact

Adds an opt-in benchmark flow only for fresh, local acceptance profiles and a separate macOS runner and report.
