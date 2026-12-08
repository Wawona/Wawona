---
description: Mandatory enforcement of Wawona pure-Rust dependencies, App Store compliance, and coding skills
alwaysApply: true
---

# Mandatory Wawona Quality & Dependency Protocol

Before planning, adding dependencies, or modifying any code:
1. Follow `00-wawona-rust-contract-invariants`, `.cursor/skills/wawona-pure-rust-appstore/SKILL.md`, `wawona-pure-rust-gate`, `rust-best-practices`, and `rust-review`.
2. Prefer 100% pure-Rust, App Store-compliant crates over C `*-sys` bindings or Linux-only libraries.
3. Before finishing any task (defer under host overload; resume when load ≤ ~2× cores):
   - Run `cargo tree -e build,normal` and scan for `cc` / `cmake` / `bindgen` / `pkg-config` / compiling `*-sys` (document known residuals; do not greenwash).
   - Run `cargo check --workspace` and targeted `cargo clippy` (full `-D warnings` is a debt burn-down, not a silent claim).
   - When touching platform/IPC/deps: `cargo check --target aarch64-apple-ios` with store-safe features.

## Domain skills (also load when the edit touches that area)

4. **Language boundary (`wawona-pure-rust-gate`):** No new Swift/ObjC/Kotlin/C product sources in Wawona.
5. **Exact Contract (`wawona-exactui-contract` + `wawona-exactui`):** Contract + Rust domain; quarantine hand UI.
6. **Hot paths (`rust-perf-compositor`):** Zero allocations in frame/input/commit paths; no locks across await/GPU/FFI.
7. **FFI (`rust-ffi-safety`):** `// SAFETY:` on every `unsafe`; RAII drop guards. Never `objc2` / `wgpu` in the product crate (Exact owns Apple UI).
8. **Build (`wawona-no-xcode-xtask` + `rust-xtask-build`):** `xtask/` only; no committed Xcode/Gradle product authoring.
9. **E2E (`wawona-appium-e2e-gate`):** Headless Rust + Appium GH rules; tip app only.
10. **Tests (`rust-testing-protocol`):** Headless state-machine tests; bridge serialization round-trips.

## Known residual (do not greenwash)

Residual C (document; do not greenwash):
- Smithay `0.7` `wayland_frontend` still depends on `xkbcommon` (C). Prefer `kbvm` for new Wawona-owned keymap code. Do not add a direct `xkbcommon` / `xkbcommon-sys` dep.
- `wayland-sys` stays in the graph with **empty** features (Rust `wl_interface` types only). Never enable `client` / `server` / `dlopen`.
- `kbvm` build.rs uses `pkg-config` only to locate `xkeyboard-config` (falls back to `/usr/share/X11/xkb`).
- Path patch: `third_party/wayland-backend` (Apple `target_vendor` for kqueue / NOSIGNAL).
- Never re-add product `coreutils` / uutils (host-Wayland compositor). That path also pulled `objc2` via `ctrlc`/`dispatch2`.

Never enable `use_system_lib`, `client_system`, `server_system`, `renderer_gl`, or Linux `backend_*` smithay features in App Store / Apple-mobile builds. Never re-add `wayland-wf-shell`, direct product `nix`, or `objc2` / `wgpu` / `raw-window-handle` Apple-host deps.
