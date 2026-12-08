---
name: wawona-pure-rust-appstore
description: Enforces 100% pure-Rust dependencies, Apple App Store compliance, iOS/macOS sandbox portability, FFI safety, zero-allocation hot paths, and ExactUI Contract rules for Wawona. Use on every code or dependency task.
---

# Wawona Pure-Rust, App Store & Architecture Rules

## 1. Pure-Rust Dependency Policy (Zero C)
- **Choose Best Pure-Rust Crates:** Always pick idiomatic, actively maintained pure-Rust crates (`kbvm`, `rustix`, `smithay` without `use_system_lib`, `cosmic-text`, `miniz_oxide`, `rustls`).
- **Hard Ban on C Glue:** Never add `*-sys` crates, `cc`, `cmake`, `bindgen`, `pkg-config`, `use_system_lib`, or `.c`/`.cpp`/`.m`/`.mm` shim files for product logic.
- **No Apple UI crates in Wawona:** Never add `objc2`, `objc2-*`, `wgpu`, or `raw-window-handle` to the product crate. Exact hosts own UIKit/AppKit/Metal paint.

## 2. Apple App Store & Sandbox Compliance
- **Public APIs Only (Exact hosts):** Exact may use public Apple frameworks only. Never private selectors or private frameworks (`GraphicsServices`, `BackBoardServices`, etc.) in store Mode A.
- **No JIT or Process Spawning:** Never request `MAP_JIT` / `RWX` memory pages, and never call `fork()`, `exec()`, or `std::process::Command` in core library crates (iOS forbids child processes).
- **Sandbox-Safe Sockets & SHM:** Never hardcode `/tmp` or `/run/user`. Place Wayland sockets inside the app's sandboxed container (`NSTemporaryDirectory()` or App Group container) while respecting Apple's 104-byte `sun_path` limit, and back `wl_shm` pools with unlinked temporary files inside the sandbox container.

## 3. Clean Rust, Performance & ExactUI Bridge
- **Isolate `unsafe`:** Keep Metal/FFI / `WWNCore*` boundary code inside dedicated `ffi`/`platform` modules with `// SAFETY:` comments on every `unsafe` block.
- **Zero Hot-Path Allocations:** Avoid heap allocations (`Vec`, `String`, `Box`, `format!`) inside frame callbacks, surface commits, and input dispatch; use newtypes for protocol IDs.
- **ExactUI Contracts:** Keep compositor state authoritative in Rust and emit strictly valid declarative ExactUI Contract syntax.
