//! Platform Integration Module
//!
//! Wawona uses a **Rust compositor/domain + Exact host UI** architecture.
//! Apple process entry, windows, and Metal layers live in the **Exact** host
//! checkout. Never add `objc2` / UIKit / AppKit crates here.
//!
//! Native hosts call into Rust via `WWNCore*` poll (`src/ffi/c_api.rs`) and
//! UniFFI domain APIs.

pub mod api;
#[cfg(feature = "profile-ios-mode-b")]
pub mod ios_modeb;

pub use api::Platform;
