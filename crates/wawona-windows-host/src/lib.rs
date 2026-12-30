//! Wawona Windows compositor host as a library.
//!
//! The wawona-windows-host binary is a thin entry point over these modules,
//! and [embed] lets another application present a Wawona session inside its
//! own window. The portable parts ([embed::model], [embed::input], [frame],
//! [input], [runtime]) build and are tested on every host; everything that
//! touches Win32 is Windows only.

pub mod embed;
pub mod frame;
pub mod input;
pub mod runtime;

#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod decoration;
#[cfg(windows)]
pub mod demo;
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod drop;
#[cfg(windows)]
pub mod gpu_capability;
#[cfg(windows)]
pub mod ime;
#[cfg(windows)]
pub mod inject;
#[cfg(windows)]
pub mod ipc;
#[cfg(windows)]
pub mod present;
#[cfg(windows)]
pub mod session_identity;
#[cfg(windows)]
pub mod wayland;
