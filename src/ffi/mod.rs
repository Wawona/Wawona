//! FFI module - Stable API boundary for platform integration
//!
//! This module provides a UniFFI-based API that platforms (macOS, iOS, Android)
//! use to interact with the Wawona compositor core.

pub mod api;
pub mod callbacks;
pub mod errors;
pub mod types;

// Re-export for convenience
pub use api::*;

pub use callbacks::*;
#[cfg(target_os = "macos")]
pub mod bridge_present;
pub mod c_api;
#[cfg(not(target_os = "macos"))]
pub mod bridge_present {
    pub fn bridge_present_auto_start_from_env() {}
    pub fn bridge_present_stop() {}
    pub fn bridge_present_pop() -> Option<Box<super::c_api::CBufferData>> {
        None
    }
}
pub mod input;
pub mod launch;
pub mod poll;
pub mod present;
pub mod ssh;

#[cfg(any(test, all(target_os = "android", feature = "android-local-shm-proof")))]
pub(crate) mod cpu_shm;
#[cfg(all(target_os = "android", feature = "android-local-shm-proof"))]
mod local_shm_probe;
#[cfg(all(target_os = "android", feature = "android-local-shm-proof"))]
mod android_native_shm;
