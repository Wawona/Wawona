//! Portable descriptors and local sockets.
//!
//! Unix builds re-export the standard types so existing Wayland code keeps the
//! same `OwnedFd` and `UnixStream`. Windows builds provide handle-backed types
//! with the same method names the Wayland crates already call.

#![allow(clippy::missing_safety_doc)]

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(unix, windows)))]
compile_error!("wawona-portable-io supports Unix and Windows hosts");
