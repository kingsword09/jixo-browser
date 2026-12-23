//! Shared CEF desktop engine adapter used by macOS x64 and Windows x64 hosts.
pub mod diagnostics;
pub mod javascript;
pub mod local;
pub mod ports;
pub mod profiles;
pub mod pump;

use super::capabilities::EngineCapabilities;

pub const fn capabilities() -> EngineCapabilities {
    EngineCapabilities::cef_desktop()
}
