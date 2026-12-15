# Design

The browser owns an Alloy window on the main thread and stops the CEF message loop after the last browser closes. CEF's official Intel framework is verified against a pinned download digest and embedded in the app. The Rust bindings use CEF API 15600. The host checks the versioned macOS API hash before initialization.

The Rust helper loads the official sandbox library before opening the Chromium framework, then invokes the CEF subprocess entry point. Separate helper bundles retain the role identifiers recognized by CEF. The browser links directly against the framework from the bundle and uses the Rust C API bindings without building the SDK's C++ wrapper.

The acceptance check uses a new temporary profile and a loopback webpage. JavaScript verifies a fixed result and requests two animation callbacks before reporting readiness. The host confirms readiness and closes the window through CEF. The check verifies the app exit status and the spawned renderer.

## Intel Mac acceptance on 2026-12-15

On macOS 13.7.8, the release package and CEF framework both reported x86_64. The ad hoc signature passed `codesign --verify --deep --strict`. Cargo reported `unstable.shared-object-storage = true` and created the store in the active Cargo home. The library tests, all-target check, formatting and Clippy checks passed.

Three consecutive runs each used a newly created profile, fetched the loopback page, checked a live child renderer with the macOS sandbox API, completed the JavaScript and frame handshake, and reached CEF shutdown with exit code zero. The app executable must match the bundle product name for helper lookup. During repeat tests, ad hoc signing caused a Keychain prompt. Only the isolated acceptance mode uses Chromium's test keychain and disables background networking. Production Keychain persistence was outside this test.
