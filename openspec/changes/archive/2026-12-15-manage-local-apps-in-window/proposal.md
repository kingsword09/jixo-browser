## Why

Local application management currently requires a separate executable invocation. Users need to select and review a package and see the resulting catalogue in the same browser window.

## What Changes

- Offer a native manifest picker in the ordinary profile and a confirmation view for installation, update and removal.
- Revalidate the chosen bytes and installation revision at commit time, then refresh the running catalogue.
- Exercise confirmation, cancellation, update, uninstall and private isolation on a disposable Intel Mac profile.

## Capabilities

### Modified Capabilities

- `jmm-app-manager` gains local user-controlled writes while the public resource handler stays read only.

## Impact

Adds CEF UI and file tasks. No automatic downloading, server execution or publisher authentication is added.
