---
name: wawona-no-xcode-xtask
description: Enforces cargo xtask packaging and tip/matrix gates without reviving committed Xcode projects, root Gradle product, or Python glue. Use when changing targets, bundles, signing, or CI ship paths.
---

# Pure-Rust xtask packaging (Wawona)

## When to invoke

- Tip / build / archive / package / ship / matrix work across `platforms.json` targets.
- Any proposal to resurrect `Wawona.xcodeproj` or root product Gradle as the authoring path.

## Rules

1. **Driver is `xtask/`**
   - Entry: `cargo xtask …` from the Wawona checkout (`xtask/` crate; not `crates/xtask`).
   - Exact bun hosts: `cargo xtask build|tip|run|archive <target>` with sibling Exact. Slices: `cargo xtask deps get <sdk> [--build]`.
   - No Nix. No committed product Xcode project. No root Gradle product chrome authoring.

2. **Signing / store**
   - Local Apple tip / Mode B tipa: xtask + `ldid` where Mode B requires it. Store IPA/AAB: Fastlane / ASC / Play as already gated (`wawona-asc-swift-support`, release naming rules). Do not invent a second store pipeline in shell/Python.
   - Mode A never ships Mode B ents / JIT / jailbreak strings.

3. **Matrix**
   - Scope = `platforms.json` aliases (`ALL_TARGETS`, `EXACT_HOSTS`, …), not a hardcoded "12 platforms".
   - Prefer `cargo xtask` check/build/tip verbs that already exist; add Rust xtask subcommands instead of new `.sh` / `.py` product gates.
   - `wawona-no-python`: no new Python. Shell only where an ABI still requires it (document Mode B exceptions).

4. **Hard rejects**
   - Reviving XcodeGen / committed `Wawona.xcodeproj` as product chrome authoring
   - Root Gradle as Machines/Settings source of truth
   - Claiming Exact-less iced/egui/gpui product chrome
