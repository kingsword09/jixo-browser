## Why

The initial performance measurements predate local applications, the installation manager and the DWebView bridge. A single process-tree total also hides the cost of individual renderers and GPU helper work.

## What Changes

- Report idle and active CPU time, physical footprint and RSS by executable role as well as the entire process tree.
- Verify process stability and totals and measure the distribution, helpers and profile left after a clean exit.
- Refresh the Intel Mac results using the same signed application as the newest compatibility reports.

## Capabilities

### Modified Capabilities

- `browser-performance` records process roles and distribution components.

## Impact

Local measurement script, tests, raw data and documentation. No product behavior changes.
