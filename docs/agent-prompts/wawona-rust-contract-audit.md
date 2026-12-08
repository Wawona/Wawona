# Adapted audit prompt (Wawona)

Use this prompt when auditing the **Wawona** checkout for the 100% Rust + Exact Contract boundary. Read `platforms.json` first. Do **not** hardcode a platform count.

```text
Audit the Wawona Compositor repository for a strict 100% Rust + Exact Contract
boundary (target state). Scope = this repo + documented Exact sibling paths.
Do not modify files until I confirm the table.

0. Read platforms.json (ALL_TARGETS / EXACT_HOSTS / SHARED_CORE) and rules
   00-wawona-rust-contract-invariants, wawona-exact-forced, wawona-pure-rust-appstore,
   wawona-host-wayland. Note quarantine: Sources/Wawona*, leftover Compose.

1. Extension / authoring audit (Wawona tree only):
   Find product .swift .m .mm .kt .java .c .cpp .h, committed .xcodeproj /
   .xcworkspace, root product Gradle/Kotlin DSL, and new product .py.
   For each hit: File | Role today | Quarantine vs delete | Pure-Rust / Exact
   replacement (Exact Apple host paint, rustix, src/ffi/c_api.rs,
   Exact apps/wawona/app.contract, xtask/). Never propose objc2 in Wawona.

2. Cargo build graph:
   cargo tree -e build,normal (cap jobs if load high). Flag cc, cmake, bindgen,
   pkg-config, and C-compiling *-sys. Separate: (a) must-remove, (b) known
   residual (smithay→xkbcommon; wayland-sys empty features; kbvm pkg-config
   probe; third_party/wayland-backend Apple patch).

3. Runtime / sandbox / DRM:
   Userland DRM/KMS/GBM (iland) only. No real /dev/dri. Mesa client modifiers
   as documented. Wayland sockets: sandbox container paths, 104-byte sun_path.
   Mode A: no MAP_JIT, no private selectors, no Command::new in core library
   crates on Apple-mobile. Mode B tips stay out of store artifacts.

4. Contract + xtask + E2E:
   Exact Contract authority = sibling Exact apps/wawona/app.contract + Rust
   domain + crates/wawona-laws. xtask/ drives tip/build/package. Appium on GH
   per wawona-appium-ui-gh; list gaps vs Rust WebDriver-in-xtask goal.
   Report per-target matrix from platforms.json (implemented / planned /
   blocked / forbidden / n/a). Never silent omit.

Output: File/Crate | Violation or residual | Pure-Rust / Exact replacement
| Priority. Wait for my confirmation before modifying files.
```

Related skills: `wawona-pure-rust-gate`, `wawona-exactui-contract`, `wawona-no-xcode-xtask`, `wawona-appium-e2e-gate`.
