## ADDED Requirements

### Requirement: Share pure-Rust NSH browser chrome across desktop hosts

The repository SHALL provide a platform-neutral NSH UI shell (`src/ui/`) written in pure Rust without QuickJS or platform-specific engine types, rendering the bottom 60pt browser tab strip, address editor, navigation controls (`←`, `→`, `↻`), native tab overview and overflow popup menus, and app settings / management view.

#### Scenario: Render browser chrome and viewport without leaking engine types

- **WHEN** the desktop host opens a browser window or an application window
- **THEN** the shared NSH UI root SHALL mount an embedded `"dweb.cef_view"` native component viewport filling the content region, display the 60pt bottom chrome bar below the viewport for the browser surface, hide the chrome bar for non-browser app surfaces, and communicate exclusively through typed `HostChannel` messages

#### Scenario: Reuse visible tab strip state across non-structural width changes

- **WHEN** the browser window resizes in width without changing the computed visible tab range
- **THEN** the shared chrome layout model SHALL retain the existing tab strip allocation without incrementing structural strip rebuild counts

### Requirement: Host CEF child browsers inside a registered NSH NativeComponent

Both macOS and Windows desktop hosts SHALL embed CEF Alloy child browsers inside host-owned top-level native windows via a registered `"dweb.cef_view"` NSH `NativeComponent`, without constructing CEF Views windows or widgets (`window_create_top_level`, `browser_view_create`).

#### Scenario: Synchronize CEF child browser geometry and tab visibility

- **WHEN** the `"dweb.cef_view"` native component is resized or the user switches tabs, opens a popup tab, or closes a tab
- **THEN** the active tab's CEF child browser SHALL match the container bounds and remain visible while inactive tab child browsers stay hidden and closing a single tab destroys only that child browser without closing its host window

#### Scenario: Prevent Windows child HWND airspace occlusion of chrome and menus

- **WHEN** the browser runs on Windows with a child CEF `HWND` mounted in `"dweb.cef_view"`
- **THEN** the 60pt bottom chrome strip SHALL remain outside the `"dweb.cef_view"` client rectangle and tab overview/overflow menus SHALL present via native popup menus above child `HWND`s

### Requirement: Coordinate CEF external message pump with native UI event loops

Desktop hosts SHALL run CEF with `external_message_pump: 1` and coordinate `BrowserProcessHandler::on_schedule_message_pump_work` with the host's main-thread native event loop (`NSApplication` on macOS, `GetMessageW` with `OleInitialize` on Windows) using a shared re-entrancy-safe pump scheduler.

#### Scenario: Coalesce cross-thread pump scheduling and shut down cleanly

- **WHEN** CEF schedules immediate or delayed message pump work from background threads while the native UI event loop is running and all browsers eventually close
- **THEN** the pump scheduler SHALL coalesce overlapping requests without re-entering `cef::do_message_loop_work()`, stop pumping before stopping NSH `AppView`s and exiting the native event loop, and complete `cef::shutdown()` cleanly on both macOS and Windows

### Requirement: Maintain macOS and Windows native windowing and acceptance parity

Migrating off CEF Views onto NSH embedded `AppView`s SHALL preserve native window management parity on macOS (`arm64` and `x86_64`) and Windows (`x86_64`), including transparent full-size macOS titlebars with per-app settings accessories, Reduce Motion preferences, independent fullscreen/minimize transitions, non-activating floating/topmost taskbars, and single-instance Windows activation.

#### Scenario: Pass live desktop acceptance suites on macOS and Windows

- **WHEN** the packaged macOS arm64 application executes all smoke, navigation, routes, profiles, JavaScript, bundle, manager, and windows acceptance suites and the packaged Windows x64 application executes its live windows acceptance suite
- **THEN** every suite SHALL pass end-to-end including clean `CEF shutdown completed` verification

### Requirement: Keep the floating taskbar's native fidelity in the shared NSH root

Both desktop hosts SHALL show the floating taskbar through one shared NSH root whose geometry comes from the platform-neutral taskbar module, with each application drawn on its own tile by its bundled icon (or its initial), an active marker, a Desk button drawn as a grid icon, a material background, and a context menu that offers to close the application under the pointer.

#### Scenario: Show application icons on the dock

- **WHEN** Desk and the browser, the module manager or an installed application are open on macOS or Windows
- **THEN** the taskbar SHALL draw the bundled SVG icon of the browser and of the module manager on their tiles, the initial of an installed application's name on a stably tinted tile, the Desk button as a grid icon, and an accent marker beside the active application

#### Scenario: Draw a material background

- **WHEN** the taskbar is shown on a desktop whose windows are behind it
- **THEN** on macOS the taskbar SHALL blur what is behind its window with the system sidebar material and keep its window shadow, and on Windows it SHALL paint a solid background that follows the system appearance with rounded corners on Windows 11 and later

#### Scenario: Close one application from its tile

- **WHEN** the user presses the secondary pointer button on an application tile and chooses the close item of the menu that opens
- **THEN** only that application's window SHALL close, with the item naming the application

#### Scenario: Drag, snap and fold on every desktop host

- **WHEN** the user drags the taskbar by its grip on macOS or Windows
- **THEN** the taskbar SHALL follow the pointer without taking keyboard focus, settle inside the work area on the nearer edge when the pointer is released, and fold or expand when the grip is double-clicked

#### Scenario: Acceptance drives the rendered taskbar

- **WHEN** a live acceptance suite switches to an application, shows the desktop or closes an application from the taskbar
- **THEN** it SHALL press the rendered NSH controls with native pointer events at the bounds the root reports instead of dispatching taskbar commands directly
