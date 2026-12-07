//! Platform Integration Module
//!
//! Wawona uses a **Rust backend + Native frontend** architecture.
//! Native frontends (macOS, iOS, Android) call into Rust via FFI.
//!
//! The Nix-free iOS Rust host (`ios`) is opt-in via `ios-rust-host` and only
//! compiles for `target_os = "ios"`. See `docs/agent-rules/wawona-ios-rust-host.md`.

pub mod api;
// Host lives in `ios_host.rs` so it does not collide with the C-stub
// directory `src/platform/ios/` (linked by Exact / legacy Xcode, not Rust).
#[cfg(all(feature = "ios-rust-host", target_os = "ios"))]
pub mod ios_host;
#[cfg(all(feature = "ios-rust-host", target_os = "ios"))]
pub use ios_host as ios;
#[cfg(feature = "profile-ios-mode-b")]
pub mod ios_modeb;

pub use api::Platform;
