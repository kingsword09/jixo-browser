# Proposal

## Why

The repository and packaged applications have been renamed to Jixo Browser, but browser home pages, native Desk and taskbar titles, acceptance assertions, smoke text, and bundled browser-icon metadata still display the previous Dweb product labels. These mixed names make the shipped UI inconsistent with the package name.

## What Changes

- Use `Jixo Browser` for browser-owned home page headings and browser surface titles.
- Use `Jixo` in the Desk masthead and `Jixo 桌面` for Desk page and native window titles.
- Use `Jixo 任务栏` for the floating taskbar's native title.
- Update macOS and Windows acceptance assertions and current smoke text to match the new labels.
- Rename the browser icon's accessible SVG metadata to Jixo Browser.
- Keep DWeb schemes, module IDs, internal origins, DWeb menu terminology, upstream project attribution, and archived historical evidence unchanged.

## Capabilities

### New Capabilities

- `product-branding`: User-visible product-owned browser, desktop, and taskbar labels use the Jixo identity while DWeb protocol and module names remain intact.

### Modified Capabilities

None.

## Impact

- Browser home-page metadata and heading in `src/library.rs` and `src/library/pages.rs`.
- Desk page and platform taskbar titles in `assets/desk.html`, `src/mac/shell/taskbar.rs`, and `src/windows/taskbar.rs`.
- Browser and Desk title assertions in macOS/Windows acceptance and `scripts/test-windows-windows.ps1`.
- Current smoke wording, the bundled browser SVG metadata, Rex workflow documentation, README lineage wording, and current macOS acceptance attribution.
- No DWeb scheme, module ID, route, resource origin, profile, database, or archived evidence changes.
