---
name: wawona-exactui
description: Enforces clean Rust architecture, FFI safety, and ExactUI Contract patterns for the Wawona Wayland compositor. Use whenever editing Rust files, platform layers, or ExactUI Contract files.
---

# Wawona & ExactUI Architecture Rules

## Rust Compositor Core
- **Isolate `unsafe` FFI:** Keep Metal/Vulkan handles and raw pointer ops inside `ffi` / dedicated modules. Never add `objc2` to this crate (Exact owns Apple UI). Expose only safe, strongly typed Rust APIs to the compositor core.
- **Newtypes for Protocol IDs:** Wrap surface IDs, buffer IDs, and client handles in zero-cost newtypes (`struct SurfaceId(u32);`) rather than passing raw integers.
- **Zero-Allocation Hot Paths:** Avoid `.clone()`, `Box::new`, or `format!` inside frame callbacks, input event dispatch, and Wayland protocol handlers.
- **Explicit Error Context:** Use `thiserror` for compositor/FFI error enums; reserve `anyhow` strictly for top-level binary or `xtask` runners.

## ExactUI & State Bridge
- **Valid Contract Syntax:** Generate clean, declarative ExactUI Contract syntax; never mix React/JSX conventions or runtime-heavy abstractions into Contract definitions.
- **Unidirectional State:** Keep compositor state authoritative in Rust. Push minimal, serializable view-models across the bridge to ExactUI rather than mutating compositor state directly from UI callbacks.
- **Verify Before Finishing:** Run `cargo check --workspace` and `cargo clippy --all-targets -- -D warnings` (plus `exact.mjs` validation if Contract files change) before concluding any task.
