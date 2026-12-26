# Make-style no-op build receipt

One local Linux target directory, Rust 1.100.1, Cargo.lock, offline dependencies,
dev opt-level=0/debug=0/incremental=0, same guest and client binary commands.
The obsolete build.rs watch of nonexistent protocols/wlroots/ made Cargo
rebuild the Wawona crate every no-op invocation. Track the actual protocols/
directory instead and track native slice environment inputs, with existing
directory watch for absent optional sidecars.

| Measure | Wall time |
| --- | ---: |
| Previous identical build (unexpected compile/link) | 34.033 s |
| Build after changing build.rs | 29.929 s |
| Subsequent identical build (no Compiling lines) | 0.538 s |

98.42% reduction / 63.3x faster for this no-op. It is not a cold build
benchmark, remote CI cache-hit claim, isolated linker-time measurement or
performance claim about the end-user app. Both linked executable SHA256
values are identical before and after the change and subsequent no-op:

- wawona-bridge-wayland-guest: 8e1290e6f75cf83507a3e460a56ec9c23eef92b47813e1bfb049d2c65dd26d88
- web-shm-client: e13046d9686f4cd3b462fd30bed924de4d50185fc5c43ce5109dae7b80b738e9

The hosted real Wayland gate now restores compatible Cargo target cache by
runner architecture, fixed Ubuntu/Rust, profile/flags, pinned external source
dependencies, lockfiles and source hash. Compatible prior target entries can
be reused under Cargo's own fingerprints; the workflow still invokes Cargo
rather than trusting stale cached binaries. Manual dispatch is a clean build.
Before actual launch it measures an identical second build, asserts zero
recompiled crates and verifies unchanged executable SHA256. The actual CPU
client read-only and pointer proof gates remain unchanged.
