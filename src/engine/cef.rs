pub mod diagnostics;
pub mod ipc;
pub mod javascript;
pub mod local;
pub mod ports;
pub mod profiles;
pub mod pump;

use super::capabilities::EngineCapabilities;

pub const fn capabilities() -> EngineCapabilities {
    EngineCapabilities::cef_desktop()
}
