# Jixo Browser

Rust implementation based on BioforestChain's upstream [`dweb_browser` `next/kmp`](https://github.com/BioforestChain/dweb_browser/tree/c3ea988e886b1944ade56017cb9bfc6a48862033/next/kmp). The first acceptance target is Intel macOS 13 or later. Upstream reference code is MIT licensed.

## Build on Intel macOS

Install the macOS Command Line Tools, Rustup, Python 3.11 or later and OpenSpec. The repository pins Rust nightly and enables Cargo's `shared-object-storage` feature in `.cargo/config.toml`. Nightly Cargo uses the object store in the active Cargo home. The packaging script locates the exact Intel nightly under `RUSTUP_HOME` (default `~/.rustup`) even if the Cargo shim is unavailable. Its PATH change applies only to the build process.

```sh
./scripts/package-macos.sh
./scripts/smoke-macos.py
open "dist/Jixo Browser.app"
```

Packaging retrieves the official CEF 156.0.35 Intel Client archive, checks its SHA-256 and bundles the framework with Rust helpers. To reuse a previously downloaded copy, set `JIXO_CEF_ARCHIVE` to its absolute path. The same checksum check applies. The output is ad hoc signed for local acceptance.

See the [OpenSpec requirements](openspec/specs) and [macOS parity checklist](openspec/macos-parity.md) for the accepted behavior and outstanding work.

The acceptance script uses a fresh profile and Chromium's test keychain to avoid prompting for real credentials on each ad hoc build. Normal launches keep the macOS Keychain enabled. When the locally signed binary changes, macOS may ask for access again.

## Desktop and taskbar

An ordinary launch opens the [Desk launcher](docs/evidence/macos-x64-desk.png). Click **浏览器**, **安装管理** or a verified application. The screenshot includes two disposable applications used by the test suite. A new empty profile starts with the two built-ins. Desk uses the reference Desk, Browser and JMM SVGs. Locally installed applications currently use the first character of their display name.

Press ⌘K on Desk to find an app by name or module ID. Escape clears the search. The native floating taskbar lists running windows and exposes a desktop command. Click an icon to bring its existing window forward. Every native surface uses a transparent titlebar. Browser, installer and PLAOC windows expose an application icon button in that titlebar, which opens the app-scoped settings panel. Press ⇧⌘D from a window or choose **桌面** in the browser menu to return. If Desk was closed, this reopens it. ⌘L on Desk opens the browser address bar. An explicit web URL still opens directly in the browser.

Installer changes refresh the desktop in the ordinary profile. The desktop runs on `https://desk.browser.dweb/` inside the local CEF resource handler. The desktop assets and the running list are unavailable to application and private profiles. See [Intel Mac desktop acceptance](docs/macos-desktop-acceptance.md) for scope and evidence.

## Application windows

On Intel macOS the browser, ordinary installer and each verified application have separate native windows. Drag the title bar to move a window and use its edges to resize it. Use the yellow button or ⌘M to put one window away. Activate the same application again to bring the live document forward. Use ⌃⌘F to enter or exit fullscreen, ⇧⌘W to close one window, and ⌘Q to quit all windows. Related app popups share their owner's window and storage. The browser tab strip and numbered shortcuts are scoped to that window.

Run `./scripts/test-windows-macos.py` with the desktop visible. The test installs two local fixtures into a temporary catalogue and checks native window numbers, movability, programmatic movement and resizing, the yellow titlebar button, restoration of an unsaved draft, fullscreen and closing windows independently. The Ventura test machine uses Stage Manager. If AppKit leaves a minimized application visible and another window is available, the host orders that application off screen until reactivation. This path does not create a minimized Dock thumbnail.

Native window transitions honor Reduce Motion. Repeated fullscreen commands wait for AppKit completion, and reactivating an application cancels its pending minimize. The [Intel Mac motion report](docs/macos-window-motion.md) includes continuous resizing, resource use, a plain AppKit fullscreen control and measurement limits.

Run `./scripts/test-drag-macos.py` to exercise the actual macOS titlebar with a short synthetic mouse drag. Keep the Mac unlocked and leave the pointer idle. This optional test requires Accessibility and mouse event access. The helper checks the foreground fixture, records the window movement and confirms that four sibling frames and the live draft survive. The helper is excluded from the signed app.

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

## Browser profiles

Use ⇧⌘N for a new private session, ⌘T to add a tab to the current session, and ⌘N for a tab in the ordinary launch profile. Private tabs show 无痕 in the tab strip, overview and window title. Their web storage and application library are memory-only. Private visits are skipped. Closing the last private tab ends the session. Files saved to disk remain at the chosen destination.

To choose a persistent profile at launch, quit the application and run the executable with a name.

```sh
"dist/Jixo Browser.app/Contents/MacOS/Jixo Browser" --profile="工作"
./scripts/smoke-macos.py --profiles
```

The default profile uses the original library location and CEF's Default directory. Named profiles have separate directories derived from the module and name. The test verifies storage and bookmarks across tabs and popups, reopens a private session after closing its last view, switches back to a live document and inspects the two disk databases after exit.

## Product compatibility

Run `./scripts/probe-macos.py` with the desktop visible and Python 3.11 or later. The default two rounds cover the local functional, offline HTML5test and WebGPU workloads. Consult the [Intel Mac report](docs/macos-engine-acceptance.md) for the raw results, unsupported media formats, independent TURN test and the planned WKWebView comparison.

Run `./scripts/measure-windows-macos.py` for the [desktop and application window benchmark](docs/macos-desktop-performance.md). It measures five states, from Desk alone through simultaneous application windows, minimization and close.

Run `./scripts/measure-macos.py` to measure one, five and ten live tabs with isolated profiles. The [Intel Mac performance report](docs/macos-browser-performance.md) includes process counts, CPU, physical footprint, RSS, startup, frame intervals and package sizes.

## DWebView JavaScript

Use `./scripts/smoke-macos.py --javascript` to verify the Rust host interface against a real CEF renderer. It registers a top-level document initializer before loading the first URL, checks the first page script on two documents and tests concurrent awaited expressions, rejection, syntax errors, timeouts and cancellation. Only host code can request evaluation. The application does not expose a network debugging port.

The same JavaScript flow also runs the Rust DWebView message-port API. It hands a real port to a page, receives a nested port, verifies ordered Unicode text and binary messages, and rejects handles after transfer, closure or document replacement. The renderer adapter is held through an opaque object reference. Payloads cross CEF's JSON interface using Base64 for bytes.

## Browser DWeb links

The address bar understands `dweb://search?q=...` and `dweb://openinbrowser?url=...`. Search reuses the selected tab. Open defaults to a new tab in the same profile. The optional `target` also accepts `_self` and `_system`. Encode the entire inner URL as a query value. Browser chrome accepts the matching `file://web.browser.dweb/search` and `/openinbrowser` module routes.

```sh
"dist/Jixo Browser.app/Contents/MacOS/Jixo Browser" --url='dweb://openinbrowser?url=https%3A%2F%2Fexample.org%2F'
./scripts/smoke-macos.py --routes
```

A launch link uses the initial tab and cannot hand off to the system browser. In-page DWeb navigation requires a user action in the selected main frame. The local test checks the macOS URL handler without opening the user's default browser. This build does not register a system-wide DWeb scheme.

## DWeb module discovery

Choose DWeb 模块 in the browser menu or visit `https://dns.std.dweb/`. The Rust handler serves this origin inside each CEF request context. It lists the browser, Desk, DWeb Name System and Install Manager modules and exposes read-only `/query?app_id=...`, `/queryDeeplink?deeplink=...` and `/search?category=...` endpoints. Use `dweb://open?app_id=web.browser.dweb` to open a browser tab. Browser chrome also accepts the matching `file://dns.std.dweb/` module routes. No system host-file or DNS change is needed.

Run `./scripts/smoke-macos.py --modules` for the real renderer origin, fetch, launch, history and private-context checks. The directory also lists a mounted local frontend in the launch profile and in its own module profile. Private sessions see only the built-in modules. The full KMP IPC protocol remains outstanding.

## Local PLAOC frontend

Quit the browser and select a local PLAOC distribution. Keep the ZIP alongside its metadata.

```sh
"dist/Jixo Browser.app/Contents/MacOS/Jixo Browser" --app-manifest="/absolute/path/to/metadata.json"
./scripts/test-bundle-macos.py
./scripts/test-bundle-macos.py --plaoc
```

The second test command requires the upstream `plaoc` executable in PATH. The application checks the neighboring ZIP against `bundle_size` and the SHA-256 in `bundle_hash`. The limits are 1 MiB of metadata, 128 MiB of archive data, 16,384 ZIP entries and 256 MiB of expanded web assets. Only `usr/www` is served in the application profile at `https://www.<id>/`. Other profiles get a local 404 for that host during this launch. The browser stores the application's data separately for each launch profile, module ID and ZIP digest. Changing the archive selects fresh web storage.

Choose the app in **DWeb 模块** or type `dweb://open?app_id=local.demo.dweb` with its actual ID. This restores the running app page when available. After you close all its tabs, opening the app again starts a new document in the same storage profile. Run either bundle test above to verify this behavior and private-session isolation.

When using a verified app, ordinary web links, new-window targets, DWeb links to the browser and address entry open external pages in the launch browser profile. The app keeps its document and its own web storage. A popup to another page on the same app origin keeps the app profile. Automatic cross-site navigation and unknown DWeb hosts are blocked. The system-browser target is handled separately.

A verified frontend may embed its own pages in frames when all ancestors share its origin. The installation manager and browser pages still disallow framing. Verified web assets support GET, HEAD and single byte ranges, including suffix requests. An unsatisfiable range returns 416. Multiple ranges and requests with If-Range get the full asset. The bundle tests compare raw bytes and headers for concurrent Fetch operations, read a range in a Service Worker and seek a VP8 WebM video. Assets still expand into memory when the module opens.

Add `--engine-out dist/preview.json` to the bundle test to run HTML5, offline HTML5test and WebGPU workloads inside the app. For the installed path use `./scripts/test-bundle-macos.py --installed --plaoc --engine-out dist/installed.json`. The [application-origin results](docs/macos-engine-acceptance.md#在应用-https-地址上复测) list cases requiring a dynamic server separately.

This is a frontend preview. Choose packages from sources you trust. The checksum verifies the supplied bytes and does not authenticate a publisher. The preview leaves the installation catalogue unchanged. Automatic updates and the PLAOC server process remain outstanding.

## Persist local applications

Use the signed executable to manage a local installation. Each command operates on the default profile unless you pass `--profile="工作"` or another name. When using these commands, quit existing browser windows first. The window reads external catalogue changes on startup.

```sh
browser="dist/Jixo Browser.app/Contents/MacOS/Jixo Browser"
"$browser" --install-manifest="/absolute/path/to/metadata.json"
"$browser" --list-apps
"$browser" --open-app=local.demo.dweb
```

Replace the example ID with the value from the list. You can also use the DWeb 模块 menu, the address bar or `--url='dweb://open?app_id=local.demo.dweb'`. Quit the app before running the following management commands.

```sh
"$browser" --update-manifest="/absolute/path/to/newer/metadata.json"
"$browser" --uninstall-app=local.demo.dweb
```

The profile's `local-apps.sqlite3` stores the verified ZIP and manifest in one transaction. The original files may then be moved. A replacement must have a strictly higher version using decimal components in KMP order. A new install, update or reinstall gets a separate web storage identity because these packages lack publisher authentication. Removal deletes the stored package record. Old CEF site data remains on disk. Preview a conflicting ID under a separate browser profile.

`./scripts/test-bundle-macos.py --installed` exercises the release executable across processes. Add `--plaoc` to use the installed upstream packager. Both use disposable directories for the catalogue, each CEF run and the intentional database corruption test.

## Install Manager

Choose **安装管理** from the menu or open `dweb://open?app_id=jmm.browser.dweb`. Select an app for its version, local ZIP size, SHA-256 and publisher verification status. **打开** activates the module profile. The [installed list](docs/evidence/macos-x64-jmm-list.png) and [application detail](docs/evidence/macos-x64-jmm-detail.png) screenshots show the signed application on the acceptance Mac with two fixture IDs sharing a display name. The manager artwork comes from the upstream MIT-licensed `assets/browser-icons/jmm.browser.dweb.svg`.

Browser chrome also accepts `file://jmm.browser.dweb/detail?app_id=local.demo.dweb` and `file://jmm.browser.dweb/isInstalled?app_id=local.demo.dweb`. The second returns a JSON boolean. The list excludes previews. Private sessions show an empty list, and an application session can inspect only its own record. In the ordinary install manager window, choose **选择文件** and select the local metadata.json beside its ZIP. Check the ID, version, size and SHA-256 and confirm the installation or update. To remove an app, select **卸载应用** in its detail view and confirm. Close the application window first. The manager and directory reflect successful changes immediately. A package selected for review is checked again before writing. Cancelling a review leaves the stored package unchanged.

Run `./scripts/test-manager-macos.py` with the desktop visible. This flow opens and cancels a real macOS chooser, passes deterministic fixture paths through the CEF callback and clicks the rendered controls. It exercises installation, cancellation, a version upgrade, removal, the private manager and the stored records in a disposable profile. For affirmative selection use `./scripts/test-manager-macos.py --native`. The native mode compiles a test-only Swift Accessibility helper with `swiftc`. It requires the test runner to have Accessibility access and the Mac desktop to be available. It creates a temporary, randomly named folder in the user's home, operates on the test app's manifest sheet and removes its fixtures after exit. The Rust host requires an exact canonical file match from CEF on all three selections. This helper is excluded from the app bundle. The macOS 13.7.8 run used the column view of the Open panel. Other panel layouts have not been verified.
