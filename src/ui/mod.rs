//! Shared pure-Rust NSH desktop UI shell (`NSH UI + dweb-core + engine adapters`).
//!
//! Strictly platform-neutral and engine-neutral: never imports CEF, AppKit, or
//! Win32 types. Desktop hosts embed [`chrome::shell_root`] and
//! [`taskbar::taskbar_root`] inside platform `AppView` instances and register
//! [`model::CEF_NATIVE_COMPONENT`] (`"dweb.cef_view"`) to mount CEF child
//! browsers into the shell viewport.

pub mod chrome;
pub mod model;
pub mod taskbar;
