# Wawona "Everywhere" Runtime Matrix

Structured build verification (CI) plus manual functional smoke per platform.

Wawona bundles no Wayland clients and no compositors. The in-app keep-set is
the compositor, Wawona Terminal (zsh, uutils, fastfetch), and Relay wasm.
Wayland clients and nested compositors (weston, niri, sway, labwc, ...) run on
a guest (Apple Container, UTM, Colima, remote host) and attach over the bridge.

For copy-pasteable exercise recipes, see [`commands.md`](./commands.md).

## Build targets (CI)

| Platform | Command | Notes |
|----------|---------|-------|
| SDK slices | `cargo xtask deps get <sdk> [--build]` | C libraries per platform (`macosx`, `iphoneos`, `iphonesimulator`, `appletvsimulator`, `watchsimulator`, `xrsimulator`, `android`) |
| Rust backend | `cargo xtask backend <sdk>` | One Cargo build per slice into `.build/backend/<sdk>` |
| Apps | `cargo xtask build <target>` | Exact hosts over a slice |
| Tip for UI proof | `cargo xtask tip <platform>` | Stamped for HEAD |
| Linux | `cargo xtask package appimage` | On Linux |

## Developer refresh workflow

After changing native dependencies:

```bash
cargo xtask deps get iphonesimulator --build
cargo xtask backend iphonesimulator
cargo xtask build ios

cargo xtask deps get android --build
cargo xtask build android
```

## Manual functional checklist

Run on each simulator, emulator, or device. Mark pass/fail with date and HEAD.

### All targets

- [ ] Boot Wawona app; Machines shows
- [ ] Wawona Terminal starts (Mode A: Wawona PTY zsh; macOS/Linux/Mode B: login shell)
- [ ] Keyboard: evdev `KEY_A` reaches a guest client as the correct keysym (protocol test: `test_keyboard_key_a_keysym`)
- [ ] Guest client over the bridge: SHM buffer visible in Present
- [ ] Guest nested compositor (weston or niri on the guest): host cursor hidden while focused

### macOS

- [ ] Guest GL client frame visible through iland
- [ ] Live resize + configure ack. No SHM buffer exhaustion (protocol test: `test_configure_serial_backlog_without_ack`)
- [ ] Apple Container guest: `wawona-container-desktop:latest` session (`sway` / `labwc` / guest `weston`) attaches to Wawona

### Android

- [ ] Boot app on emulator or device
- [ ] Guest client over the bridge visible
- [ ] Keyboard regression

### watchOS

- [ ] Local zsh **not** offered. [WATCHOS-SCOPE.md](../ios-local-shell/WATCHOS-SCOPE.md)

### Linux

- [ ] `cargo xtask package appimage`
- [ ] Guest clients against the Linux host build

## Automated test-ID mapping

Each manual checklist item maps to an automated verifier. IDs are Rust test
fns, xtask lanes, or agent-device replays.

| Manual item | Automated ID | Kind | Status |
|-------------|--------------|------|--------|
| Boot Wawona app / client connects | `test_client_connection`, `test_compositor_protocol` | rust | done |
| Registry advertises core globals | `test_protocol_matrix_core_globals_advertised` | rust | done |
| Advertisement honesty per profile | `test_protocol_matrix_profile_honesty` | rust | done |
| Protocol manifest not drifted | `test_generate_protocol_status_manifest` | rust+ci | done |
| SHM buffer visible | `test_shm_protocol`, `cargo xtask lab macos-runtime` (host PATH clients) | rust+xtask | done (macOS) |
| Keyboard `KEY_A` to keysym | `test_keyboard_key_a_keysym` | rust | done |
| Live resize + configure ack | `test_configure_serial_backlog_without_ack` | rust | done |
| Window maximize/fullscreen transitions | `test_window_maximized_transition`, `test_window_fullscreen_transition` | rust | done |
| Subsurface sync commit | `test_subsurface_sync_commit` | rust | done |
| Pointer lock / relative motion | `test_pointer_lock`, `test_relative_pointer_motion` | rust | done |
| dmabuf feedback resolves | `test_protocol_matrix_dmabuf_feedback_resolves` | rust | done |
| iOS boot + Terminal (UI) | `.agent-device/wawona-ios-smoke.ad` | agent-device | done |
| Android boot + Terminal (UI) | `.agent-device/wawona-android-smoke.ad` | agent-device | done |
| Keep-set clients per platform | `cargo xtask lab matrix` | xtask | done |
| Guest nested compositor | `cargo xtask lab capability` (Linux host distribution weston) | xtask | pending |
| Catalog guests | Appium Colima guests (`Tests/appium`) | appium | in progress (`ui-appium.yml`) |
| Apple UI flows | Appium XCUITest / Mac2 (`Tests/appium`) | appium | in progress |
| Android UI flows | Appium UiAutomator2 (`Tests/appium`) | appium | in progress |
| Linux UI | Appium AT-SPI2 / Linux driver | appium | in progress |

Run locally: `cargo xtask lab macos-runtime`; `cargo xtask lab matrix`;
`agent-device replay .agent-device/<name>.ad`.
