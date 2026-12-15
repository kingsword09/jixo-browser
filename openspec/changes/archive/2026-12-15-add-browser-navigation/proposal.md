## Why

The host currently shows one CEF page. The reference browser places page controls at the bottom, keeps separate web views for tabs and opens an address editor when the current tab is selected.

## What Changes

- Add a bottom tab bar, navigation actions and native address editing to the Alloy window.
- Handle new, select, close and popup tabs. Keep each tab's renderer state and navigation stack.
- Interpret web addresses and keyword searches in Rust. Open a local Dweb Browser home page for an empty tab.
- Exercise real CEF navigation and tab lifetime in an isolated Intel macOS test.

## Capabilities

### New Capabilities

- `browser-navigation` covers the desktop tab strip, address entry and CEF navigation.

## Impact

Affects Rust browser lifecycle, launch options and the packaged acceptance suite. The visual preview grid, library pages, configurable search engines and DWeb deep links remain separate changes.
