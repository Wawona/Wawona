---
name: wawona-exactui-contract
description: Enforces the pure-Rust Exact Contract boundary for Machines/Settings without new Swift, ObjC, or Kotlin native modules inside Wawona. Use when changing compositor state, surfaces, input, or Exact Contract chrome.
---

# Exact Contract boundary (Wawona)

## When to invoke

- Compositor state, surface handles, input, prefs/profiles, or Exact Machines/Settings chrome.
- Any temptation to add SwiftUI/Compose/Expo native modules inside Wawona.

## Contract rules

1. **Authorities**
   - **Chrome structure:** sibling Exact `apps/wawona/app.contract` (forced Exact). Validate with Exact `bun scripts/exact.mjs` / `cargo xtask agent` / `wawona-exact-contract`.
   - **Product policy / schema:** Rust `src/domain` + UniFFI (stage into `.build/`; never commit generated Swift/Kotlin).
   - **Laws / transitions:** `crates/wawona-laws` + Bend as gated. Do not invent a second navigator.
   - There is **no** Expo RN product shell. Exact hosts paint; Contract stays `no-tells`.

2. **No Wawona-owned foreign UI modules**
   - Do not add Swift / ObjC / Kotlin Expo or hand Machines chrome in Wawona.
   - Exact host adapters (Swift/Kotlin/… paint) live in the **Exact** checkout. Quarantine leftover `Sources/WawonaUI` / Compose until dual-run delete (`wawona-exact-dual-run`).

3. **Surface handoff**
   - Present stays on Rust compositor + Exact/host surface (`CAMetalLayer` in Exact, AHB / Wayland SHM/dmabuf as allowed). Do not serialize framebuffer pixels through Contract JSON. Never `objc2` in the Wawona crate.

4. **Non-blocking bridge**
   - Contract / host commands enter domain + compositor via bounded channels / poll (`calloop` / `WWNCore*` poll). UI must not stall Wayland client frame callbacks.

5. **Verify**
   - Contract: Exact `contract build … --json --errors-only`.
   - Rust: `cargo check --workspace` (cap jobs under load). Skill `wawona-exactui` for hot-path / FFI hygiene.
