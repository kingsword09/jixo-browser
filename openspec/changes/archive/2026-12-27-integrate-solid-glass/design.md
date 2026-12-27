# Design: Solid Glass browser chrome on NSH 0.11.0

## Decision

Use the `nsh-solid-glass` public layer as an NSH UI dependency, pinned to an immutable release revision. Build a product-owned browser shell that composes public Solid Glass components and theme tokens. The shell may adapt browser-specific navigation and tab controls because the library's general-purpose application shells do not own browser semantics.

## Boundaries

- Rust browser/core code remains authoritative for tabs, navigation, DWeb routes, profiles, bookmarks, installed modules, downloads, CEF lifecycle and window lifecycle.
- The UI receives an immutable browser snapshot and sends typed actions over the existing host boundary. UI messages are validated and dispatched on the owning Rust UI thread.
- `dweb.cef_view` remains a host-registered native component. CEF must remain outside Solid Glass and outside the web-page process.
- Solid Glass imports must come from `src/sg/index.ts` and its documented public layer. The demo gallery is excluded.
- All directly declared NSH crates and platform crates move in lockstep to 0.11.0. Enable the smallest feature set that supports the compiled TSX bundle.

## Bundle and source pin

Pin the upstream public library and theme at the release revision documented by `nsh-solid-glass` (currently `sg-v2.4.2`). The application-owned TSX entrypoint lives outside the dependency's demo tree. Its bundle is produced reproducibly using the NSH 0.11.0 toolchain and is loaded by the existing `AppView` on both desktop platforms. The clean-checkout path must make the pinned source and bundle generation explicit, and release packaging must include the bundle.

## Migration shape

1. Establish an independent OpenSpec change and validate it before code edits.
2. Upgrade NSH crate versions and resolve any 0.11.0 API changes while preserving the Rust root as a buildable fallback during the host bridge spike.
3. Build a minimal Solid Glass TSX root around a native `dweb.cef_view` slot and prove snapshot/action round trips on the existing host.
4. Migrate browser chrome incrementally. Keep the Rust host protocol and Rust-owned browser model as the source of truth. Port taskbar and other application surfaces only when they are part of an explicitly verified follow-up.
5. Remove the old Rust chrome root only after parity acceptance proves the TSX root covers its supported behavior.

## Risks and mitigations

- **NSH runtime version and API changes**: pin the entire crate family to 0.11.0 and let compile/test failures identify host API adjustments.
- **JS root and custom native component support**: validate this first with a small root. If `AppView` cannot expose the registered component in a JS app, stop the UI migration and keep Rust chrome while resolving the NSH integration contract.
- **Build reproducibility**: pin the Solid Glass release and NSH compiler version, check bundle freshness in CI, and avoid a build that silently downloads floating sources.
- **Host bridge drift**: preserve one Rust protocol schema and add serialization/round-trip tests for all commands the new root uses.
- **Windows native input and child-HWND airspace**: keep the CEF viewport as a sibling layout region and verify the real Windows host before retiring the fallback.

## Non-goals

- Replacing CEF or changing DWeb engine capabilities.
- Porting the component library's preview gallery into the browser.
- Migrating profile, download, history or module-management semantics into JavaScript.
- Reworking platform window ownership or CEF message-pump behavior except for necessary NSH 0.11.0 API compatibility.
