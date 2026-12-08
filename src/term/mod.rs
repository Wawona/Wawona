//! RETIRED product path: in-process Terminal VT (former libghostty-vt).
//!
//! Host-Wayland ships no product Terminal. This module stays as quarantine
//! stub (`engine_stub`) so UniFFI symbols keep linking until dual-run delete.
//! Do not re-enable `libghostty-term` / `pkgconfig-ghostty-vt`.

#[cfg(target_os = "android")]
mod android_shell;

mod cell;

#[cfg(feature = "libghostty-term")]
mod key_input;

#[cfg(feature = "libghostty-term")]
#[path = "engine.rs"]
mod engine;

#[cfg(not(feature = "libghostty-term"))]
#[path = "engine_stub.rs"]
mod engine;

mod ffi_surface;
mod uniffi_api;

pub use cell::WwnTermCell;
pub use engine::{
    recommended_scroll_cap, PlacedImage, StyledLine, StyledSpan, VtEngine,
};
pub use uniffi_api::{TerminalImage, TerminalLine, TerminalSession, TerminalSpan};
