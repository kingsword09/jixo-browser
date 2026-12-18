//! Engine-neutral DWebEngine contracts, runtime capability descriptors, and
//! platform-independent JavaScript, MessagePort, Profile, and Local Resource cores.
pub mod capabilities;
pub mod javascript;
pub mod local;
pub mod ports;
pub mod profiles;

#[cfg(any(
    all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(target_os = "windows", target_arch = "x86_64")
))]
pub mod cef;
