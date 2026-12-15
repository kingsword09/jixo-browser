## Why

BrowserHomePage.kt lists downloads as the fourth home destination. The current Alloy browser needs an explicit handler to let a user save an attachment and revisit its transfer status.

## What Changes

- Add CEF download callbacks and a local downloads page with progress and transfer controls.
- Store download metadata in the selected profile and mark unfinished transfers interrupted after a restart.
- Verify a real loopback attachment in a disposable test profile.

## Capabilities

### New Capabilities

- `browser-downloads` covers choosing a destination, tracking a transfer and revisiting the saved record.

## Impact

Normal downloads use the native save dialog. Test mode accepts only three known loopback transfers and suggests destinations inside an unused test profile.
