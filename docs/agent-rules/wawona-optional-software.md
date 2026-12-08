# Optional software (wasm and deb)

## No bundled clients or compositors (owner directive, 2026-12-07)

Wawona bundles **no** Wayland clients and **no** compositors. No weston,
weston clients, niri, foot, fuzzel, kmscube, cubes, or demos in any product
artifact, and no C compositor code in the Wawona tree. This overrides any
move-set, transition, in-app archive, or unlink text below.

Wayland clients and nested compositors (weston, niri, sway, labwc, ...) run
on a guest (Apple Container, UTM, Colima, remote host) and attach over the
bridge. Remote support stays: nested-compositor cursor hide, profile label
detection, recipe commands that run on the guest, Appium Colima guests.

Keep-set in the app (host-Wayland): compositor (Smithay) + ExactUI machine
profile GUI + bridge. No Terminal, no bundled shell CLIs (zsh / uutils /
fastfetch). Guests bring userland. Wawona CLI = machine control only.

Authority for what stays inside the Wawona app versus what installs later from
`repo.wawona.io`. Cursor rule: `wawona-optional-software`. Native compositor
rule: `wawona-native-compositors`.

## Goal

Ship the compositor + ExactUI Machines GUI. Guests bring shells and Wayland
clients. Host-Wayland: no in-app terminal / uutils / fastfetch / waypipe-rs.

## Keep-set (in every artifact)

| Component | Owner | Patches |
|-----------|-------|---------|
| Smithay compositor + iland present | Wawona / iLand | Product |
| ExactUI Machines / Settings | Exact `apps/wawona` | Contract |
| Own guest bridge | `crates/wawona-bridge` | Product |

Retired from product keep-set: Relay wasm, Terminal / Ghostty, zsh, uutils,
fastfetch, Native Shell, waypipe-rs (see `wawona-host-wayland`).

## Move-set

| Package | Destination | App Store patches |
|---------|-------------|-------------------|
| weston, niri | Deb (WASIX nested later, research) | Delete |
| foot, weston-terminal | Deb | Delete |
| weston-simple-shm and weston toys | Deb | Delete |
| kmscube, gbm-es2-demo, opengl-cube, vkcube, weston-simple-egl | Deb | Delete |
| hello-wasi-gui, chess-wawona | Wasm P1 | Already wasm |
| gtk4-hello, wayland-bridge-smoke | `catalog/wasm/gui`, `abi = wasix` | Link gtk4 lib. Wasmer hosts only. |
| GTK and similar | `catalog/wasm/lib` (gtk4) plus a deb when one exists | Do not add in-app |

Deb audience on `repo.wawona.io`: jailbreak iOS rootless/rootful only (Sileo).
No Termux. That host does not publish wasm. Linux amd64/arm64 debs may live
elsewhere; they are not a Termux path on repo.wawona.io.

## Deb rules

- Upstream process. Fork/exec/JIT allowed.
- Platform substitution only (port fidelity).
- Never `apple-mobile.nix` / renamed `*_main` / in-process cairo skips.
- After unlink: delete patch files and `verify-*-ios-patches.py` anchors for that client.

## Unlink: audit what rode along on the link line

Dropping a client's ldflags helper from `deps.nix` also drops every
keep-set archive that helper happened to carry. The weston helpers were the
only provider of three keep-set inputs, and removing them left the Apple
targets with undefined symbols that look unrelated to weston:

| Lost with the weston helpers | Owns | Symptom |
|---|---|---|
| `-force_load libwwn-pty.a` (`westonToytoolkitLdflags`) | in-process shell ABI + store-safe dispatch | `_wawona_dispatch_*`, `_wwn_pty_ios_*`, `_wwn_zsh_soft_exit` |
| `-lwayland-server` (`westonCompositorLdflags`) | watchOS mini server, and the `xdg-shell-protocol.o` merged into that archive | `_wl_display_*`, `_wl_global_create`, `_wl_resource_*`, `_xdg_*_interface` |
| `-liconv` | zsh `zreaddir` / `getkeystring` | `_iconv`, `_iconv_open`, `_iconv_close` |

Two more classes show up only after the keep-set link is restored:

- **Weak optional-software refs become hard errors.** Darwin does not treat a
  weak *declaration* in a `-force_load`ed object as allow-missing the way ELF
  does. `wawona-dispatch.o` references every client entry point it can start,
  so unlinking phoon / foot / fuzzel / weston / niri needs stub definitions in
  `src/platform/ios/WWNAppleMobileOptionalStubs.c` and
  `src/platform/watchos/WWNWatchStubs.c`, including the
  `wwn_weston_compositor_is_running` / `wwn_niri_main_*` probes. Swift
  `@_silgen_name` references (`kmscube_main`, `gbm_es2_demo_main`) are strong,
  not weak, and need the same stubs.
- **Do not `-force_load libiland_userland.a` on a target with no ANGLE.** That
  archive carries iland's EGL shim built with `ILAND_ANGLE_STATIC`, so
  force-loading imports 24 `angle_egl*` symbols. Store Apple-mobile presents
  through Metal and bundles no ANGLE. Use a lazy `-liland_userland` with
  `-Wl,-u` roots on the Mode A present ABI (`iland_drm_*`); nothing else in the
  archive references EGL, so `egl.c.o` drops out and the userspace DRM/KMS/GBM
  path still links.

Before pushing an unlink, link the affected app target locally
(`wawona-local-before-ci`). The watchOS and iOS failures above were four Gate
cycles apart because each one only surfaced after the previous was fixed.

## Machines

Default: empty machine list / user or pairing profiles. No Native Shell /
Terminal seed. Store UI never offers APT.
