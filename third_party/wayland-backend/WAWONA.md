# wayland-backend (Wawona path patch)

Upstream: crates.io `wayland-backend` 0.3.17.

Change: every Darwin socket / kqueue `cfg(target_os = "macos")` becomes
`cfg(target_vendor = "apple")` so iOS, iPadOS, tvOS, watchOS, and visionOS
compile the pure-Rust backend (no `client_system` / `server_system`).

Do not enable the `log` feature here: that compiles C shims via `cc`.

Re-vendor when bumping the crates.io pin; keep the Apple vendor cfg diff.
