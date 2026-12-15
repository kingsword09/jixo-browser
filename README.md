# Fde2e Browser

Rust port of [DWeb Browser `next/kmp`](https://github.com/BioforestChain/dweb_browser/tree/c3ea988e886b1944ade56017cb9bfc6a48862033/next/kmp). The first acceptance target is Intel macOS 13 or later. Upstream reference code is MIT licensed.

## Build on Intel macOS

Install the macOS Command Line Tools, Rustup, Python 3 and OpenSpec. The repository pins Rust nightly and enables Cargo's `shared-object-storage` feature in `.cargo/config.toml`. Nightly Cargo uses the object store in the active Cargo home.

```sh
./scripts/package-macos.sh
./scripts/smoke-macos.py
open "dist/Fde2e Browser.app"
```

Packaging retrieves the official CEF 156.0.35 Intel Client archive, checks its SHA-256 and bundles the framework with Rust helpers. To reuse a previously downloaded copy, set `FDE2E_CEF_ARCHIVE` to its absolute path. The same checksum check applies. The output is ad hoc signed for local acceptance.

See the [OpenSpec requirements](openspec/specs) and [macOS parity checklist](openspec/macos-parity.md) for the accepted behavior and outstanding work.

The acceptance script uses a fresh profile and Chromium's test keychain to avoid prompting for real credentials on each ad hoc build. Normal launches keep the macOS Keychain enabled. When the locally signed binary changes, macOS may ask for access again.

## Browser navigation

Click the selected bottom tab or press ⌘L to edit the address. Use ⌘T to add a tab, ⌘W to close one, ⌘1 through ⌘9 to switch, ⌘[ and ⌘] to navigate, ⌘R to reload and ⌘Q to quit. The tab count opens the list of tabs. The local home page uses the upstream MIT-licensed launcher artwork from `assets/browser-drawable/ic_launcher_foreground.xml`.

Run the navigation flow with a fresh loopback server and disposable profile.

```sh
./scripts/smoke-macos.py --navigation
```

## Browser library

Press ⌘D to save or remove a bookmark, ⇧⌘B to show bookmarks and ⌘Y to show history. The home page and the menu also open `about:bookmarks`, `about:history` and `about:engines`. Search uses Bing's HTTPS template until a different engine is selected. These pages are rendered in CEF with no external web server. Browser library data is stored in `browser-library.sqlite3` under the selected data directory, separately from CEF's own browsing data. Removing a library entry only changes this application database.

## Downloads

Choose 下载 on the home page or press ⌘J to see transfers. A regular download opens the macOS save dialog. Active transfers support pause, resume and cancellation. Removing a completed record leaves the saved file intact. A transfer without a live CEF callback after restart is marked interrupted.

The navigation acceptance flow serves three local transfers. It compares a 2 MiB attachment byte-for-byte after pause and resume, cancels the second transfer through the downloads page, and checks that a third transfer opens a real macOS save panel before canceling it. All suggested test destinations are under the disposable profile.
