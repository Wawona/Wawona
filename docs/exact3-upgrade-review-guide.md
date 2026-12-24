# Wawona Exact 2 to Exact 3 Upgrade: PR Review Guide

This guide ties together Wawona's product/bridge changes in `Wawona/Wawona` (PR #257) with the companion framework PR in `Wawona/exact` (PR #2, `feat/exact3-wawona-platforms-hermes` -> `exact3-upstream-base` at `040fb9ae6c`, pinned tested revision `631871873f` in `exact3-integration.toml`). It tracks Windows PR #256 coordination, hardened WebSocket bridge evidence, the pure-Rust `cargo xtask ui-matrix` harness, the standalone AppKit reference lab (`labs/native-ui-ref/macos-appkit/`), all 15 targets in [platforms.json](../platforms.json), and PR CI root causes.

## 1. Repository Boundary & Windows Coordination

- **`Wawona/Wawona` PR #257 (base `development` at `353ce5a0`):**
  - `crates/wawona-bridge/src/ws_bridge_impl.rs`: hardened stdlib RFC 6455 WebSocket bridge with loopback-only default, constant-time bearer/subprotocol/query token auth, Origin validation, strict per-session isolation (`/ws/<sessionId>`), bounded headers/connections/payloads/timeouts, single writer thread with bounded latest-frame slot (size 1), zero raw keystroke logging, explicit `input_unsupported` status, and Sub-filter + fixed-Huffman RLE PNG compression (`--ws-format stored|compressed`).
  - `crates/wawona-bridge/src/bin/wawona-bridge-host.rs`: preserves Ben's PR #256 `#[cfg(unix)]` / `#[cfg(not(unix))]` platform guards verbatim (the only overlapping file between PR #256 and PR #257). On non-Unix targets it exits 2 and points to `wawona-windows-host`.
  - `xtask/src/ui_matrix.rs` + `xtask/src/main.rs`: pure-Rust `cargo xtask ui-matrix` replacing `scripts/capture_ui_matrix.py` (deleted so the `no-python` CI gate passes without weakening it). Dynamically discovers `git rev-parse`, `android` / `ANDROID_CLI_BIN`, booted simulators via `xcrun simctl list devices booted -j`, uses unique temp dirs, `OwnedChild` drop cleanup, SHA-256 artifact hashes, and strict macOS `codesign --verify --deep --strict` + `otool -L` closure / `@rpath/` / duplicate-basename checks.
  - `docs/exact3-upgrade-review-guide.md`: this tracking and LLM review guide.
- **Ben's Windows PR #256 (`cursor/windows-native-wayland-present` -> `development`):**
  - No unrelated Git histories are merged; PR #256 and PR #257 share only `wawona-bridge-host.rs` and preserve Windows conditional compilation cleanly.
- **`Wawona/exact` PR #2 (`feat/exact3-wawona-platforms-hermes` -> `exact3-upstream-base`, pinned `5a75ea0c86`):**
  - Product-to-framework contract: Wawona owns `app.contract`, `app.ts`, machine profiles, assets, `wawona-bridge`, and compositor core. Exact owns reusable framework/host support, schema metadata, Wear OS runtime identity (`UI_MODE_TYPE_WATCH` / `FEATURE_WATCH`), Hermes pin registry (`js/api/src/hermes.rs`), `host/asteroid/` scaffold, macOS `host.macos.link` dylib bundling + `Text.swift` descender floor, Android M3 Expressive fixes, and Web focus-outline handling.
- **Staged product app handoff:** `exact3-port/apps/wawona/` stays untracked outside `Wawona/exact` and will replace Exact 2's `apps/wawona/` once iOS/iPadOS `module_link` and remaining HIGH UI findings close.
- **Unrelated local state preserved:** The detached `Wawona/Wawona` dev checkout (`9c5350d8`, 311+ dirty entries), read-only `exact` (Exact 2), and `wawona-deps-src` are untouched.

## 2. Hardened Rust WebSocket Bridge Verification (`8d1c0995`)

- Unit/concurrency/security tests: `cargo test -p wawona-bridge --bin wawona-bridge-host` (**4/4 pass**, `0.74s`):
  - `config_rejects_no_auth_and_unencrypted_remote`
  - `per_session_auth_stale_tokens_and_isolation`
  - `simultaneous_register_disconnect_and_prune_release_capacity_once`
  - `exhausted_handshakes_deadline_and_unchanged_new_viewer`
- Release build: `cargo build --release -p wawona-bridge --bins` (0 warnings in `wawona-bridge`).
- Benchmark (`./target/release/wawona-bridge-host --ws-bench`, `1280x720` BGRA Wayland desktop frame, `3,686,400` raw bytes, 10 iterations):
  - `stored_png`: `3,687,468` B (`1.000x`), `14.19 ms`.
  - `compressed_sub_rle_png`: `378,656` B (`0.103x`, `89.7%` bandwidth saving), `11.37 ms`.
  - `unchanged_skip_hash_ms`: `0.0 ms`.
- CLI negative checks:
  - Unauthenticated loopback (`--ws 127.0.0.1:0`): refused (`RC_NO_AUTH=1`).
  - Unencrypted remote (`--ws 0.0.0.0:9999 --ws-allow-remote` without `--ws-tls-terminated`): refused (`RC_NO_TLS=1`).
  - Sanitized session ID collision (`--dial /tmp/a-b.sock --dial /tmp/a:b.sock`): refused (`RC_COLLISION=1`).
- Input stays explicitly `"input": "unsupported"` until an authenticated Wayland seat sink is attached.

## 3. Android v16 Accessibility & Select Evidence (All 7 Reachable Screens)

Verified via `android apksim -- ctl dump-views` against `/tmp/exact3-wawona-android-v16/app.apk` (Exact 3 `631871873f`):

| Screen | Unnamed Clickable (`desc` and `text` empty) | Spinner Labels |
| --- | --- | --- |
| `machines` | `0` | none |
| `detail` | `0` | none |
| `edit` | `0` | `select-tagColor='Blue'`, `select-pair-method='Apple Container'` |
| `settings` | `0` | none |
| `settings_display` | `0` | `select-compositorBackend='Auto'` |
| `settings_input` | `0` | `select-touchInputType='Multi-Touch'` |
| `settings_tags` | `0` | `select-tagHue='Blue'` |

## 4. CI Failure Root Causes (`development` vs PR #257)

- **Fixed in PR #257:**
  - `no-python`: deleted `scripts/capture_ui_matrix.py` (ported to `cargo xtask ui-matrix`), removed `pip` invocations from `scripts/install-wwn-mcp.sh` and `scripts/wwn-mcp`.
  - `OSV dependency scan`: added `Tests/darwin-assoc/Cargo.lock` to `.github/osv-lockfiles`.
- **Remaining CI runner environment blockers (not weakened):**
  - `Rust formatting`: root `Cargo.toml` references sibling `../framebuffer-replace/crates/fb-backend-macos/Cargo.toml`, absent on CI runner.
  - `xtask: clippy and tests`: unit tests `include_str!` `../../.deps/macosx/slice.json` and `../../tests/fixtures/native-slice-lib-dirs-regression.json`, absent on runner.
  - `Check: Swift matches Rust policy` and `bridge + proof (macOS)`: runner lacks `.deps/macosx/dyld_library_path` (`cargo xtask deps get macosx`).

## 4. Complete 15-Target Platform Matrix (`platforms.json`)

Every ID in `platforms.json` is listed with build, UI audit, and product/compositor status kept strictly distinct.

| Target ID | Label | Exact 3 Host | UI Audit Grade (Before -> After) | Compositor / Transport Status | Primary Open Gap |
| --- | --- | --- | --- | --- | --- |
| `macos` | macOS | `host/macos` | `D+` -> `C+` (`detail`/`edit`), `B+` (`input`), `D` (`display`/`tags`) | `Wawona.app` passes `codesign --verify --deep --strict` + `@rpath/` dylib closure via `cargo xtask ui-matrix` | `F05` AppKit footer descender clip; `F09` launch split sidebar |
| `ios` | iOS | `apple/` | `D` (Dec 21 Exact 2 sim only) | Static `libwawona.a` built; Exact 3 sim link blocked | `F02` `apple/stamp/src/classify.rs:596-632` (`module_link: false`) |
| `ipados` | iPadOS | `apple/` | `D` (Dec 21 Exact 2 sim only) | Same Exact 3 sim link blocker as `ios` | `F02` `module_link: false` |
| `android` | Android | `android/` | `C-` (`edit`), `A-` (`settings`), `D` (`input`/`tags`), `C` (tablet) | `SurfaceView` + honest `Attach Compositor` HUD (`libwawona.so` not packaged) | `F03` `unnamedButtons`, `F04` raw `<select>` values, `F07` tablet split, `.deps/android` JNI slice |
| `wearos` | Wear OS | `android/` (`host.android.wear`) | `F (1.0)` -> **`A- (9.0)`** (`454x454`) | Captured by `cargo xtask ui-matrix --android-profile wear` (pure black watch UI, 3 cards above fold) | Rotary crown scroll and Wear tiles |
| `web` | Web | `web/` | `C+`/`C` -> **`A-`** (`mobile` detail/settings/input/present, `desktop` edit/present) | Hardened Rust WS bridge (`--ws-format compressed`, `89.7%` saved) | Desktop 2-pane split layout; seat injection |
| `windows` | Windows | `host/windows` | NOT RUN | PR #256 (`cursor/windows-native-wayland-present`); `#[cfg(not(unix))]` stub preserved | Windows host MSVC packaging + Hermes pin |
| `linux` | Linux | `host/linux` | NOT RUN | Headless Exact 3 crate exists | `cli/src/ops/linux/providers.rs:142` (`local/*` + `app.ts`/`app.ibc`) |
| `asteroidos` | AsteroidOS | `host/asteroid` | NOT RUN | Scaffolded (`240x240` round viewport, `cargo check` pass) | Qt6/QML native shell + Hermes pin |
| `watchos` | watchOS | Planned (`apple/watchos`) | NOT RUN | Trial plist/Swift under `host/trials/watchos` | Dedicated Exact 3 presenter + Scope 2 Hermes |
| `tvos` | tvOS | Planned (`apple/tvos`) | NOT RUN | Trial plist under `host/trials/tvos`; Hermes sim pin published | Focus Engine presenter + CLI wiring |
| `visionos` | visionOS | Planned (`apple/visionos`) | NOT RUN | Trial plist under `host/trials/visionos`; Hermes aliased to iOS sim | Spatial presenter + CLI wiring |
| `carplay` | CarPlay | Planned (`apple/carplay`) | NOT RUN | Template-only (`CPListTemplate`, zero freeform UI) | `EXACT_CARPLAY=1` renderer |
| `android_auto` | Android Auto | Planned (`android/auto`) | NOT RUN | Car App Library templates only | `EXACT_ANDROID_AUTO=1` renderer |
| `external_display` | External display | Planned (`apple/external`) | NOT RUN | Paint-only secondary scene delegate | Primary owns input; secondary scaling |

## 5. Finding Closure Summary (Strict Zero-Inflation Rubric)

Any screen with an active HIGH escalation trigger is capped at `D` max.

| ID | Severity | Status | Evidence |
| --- | --- | --- | --- |
| F01 (Wear OS identity) | HIGH | **FIXED** | `page.platform == "wearos"` via `UI_MODE_TYPE_WATCH` / `FEATURE_WATCH`; visually confirmed `A- (9.0)` |
| F06 (Web `unnamedButtons=10`) | HIGH | **FIXED** | `SettingsCatalogList` `aria-label`; `unnamed=0` on all 14 Web screens |
| F08 (Android `Summary` padding + slivers) | HIGH | **FIXED** | `ExactCanvasView.kt:982`, `ExactFieldHost.kt:1006-1030` |
| F10 (Web blue outline + `/settings` hub) | MEDIUM | **FIXED** | `output.rs:123` (`div[tabindex='-1']:focus`) + compact `openSettings` |
| F11 (Platform capability filtering) | MEDIUM | **FIXED** | `Desktop` macOS-only; `Swap Command and Option` Apple-only; touch toggles hidden on macOS |
| F12 (Switch accent consistency) | MEDIUM | **FIXED** | Unified Settings sections to `-exact-system-blue` |
| F13 (`symbol:forward-chevron` + `Create Tag` pill) | MEDIUM | **FIXED** | Portable chevron + rounded pill `Create Tag` |
| F14 (macOS `"Remote machine"` vs `"Local"`) | MEDIUM | **FIXED** | `Organization.swift` shows `"Local container"` + `shippingbox` |
| F07 (Android Tablet search & split) | HIGH | **PARTIAL** | Search pill visible; 2-pane split open |
| F09 (macOS/Web 2-pane split) | MEDIUM | **PARTIAL** | `Remove Machine...` width fixed on Web; `navigationSplit="split"` open |
| F03 (Android `unnamedButtons`) | HIGH | **OPEN** | `machines`/`edit`: 2; `settings_tags`: 8 (template `aria-label` on image buttons) |
| F04 (Android raw `<select>` labels) | HIGH | **OPEN** | Core scene writer sends `<option>` `value` instead of caption text |
| F05 (macOS footer descender clip) | HIGH | **OPEN** | AppKit footer frame height still clips 2-3px |
| F02 (iOS/iPadOS Exact 3 `module_link`) | HIGH | **BLOCKED** | `apple/stamp/src/classify.rs:596-632` |

## 6. Mandatory LLM Reviewer Rules

1. **Wawona-owned code is Rust:** `crates/wawona-bridge/src/ws_bridge_impl.rs` and `xtask/src/ui_matrix.rs` are Rust. Zero Python source files remain in this PR.
2. **No em dashes / no Nix:** Reject em dashes (U+2014), word-joining en dashes, and `/nix/store` path references.
3. **No fake compositor pixels:** Never claim a target is live without real transport/frame evidence. WebSocket bridge honestly reports `"input": "unsupported"` until a Wayland seat sink is attached. Android honestly reports `libwawona.so not packaged` on its mounted `SurfaceView`.
4. **Platform-native standards:** Apple HIG + Accessibility (`44pt`), Google Material Design 3 Expressive + Accessibility (`48dp`, `contentDescription`, Material Icons only), WCAG 2.2 AA on Web.
5. **Security audit focus for `ws_bridge_impl.rs`:** verify constant-time token comparison, Origin allowlist, per-session broadcast isolation, RFC 6455 masking/RSV/control/fragmentation/UTF-8 checks, bounded header/payload/connection caps, single-writer latest-frame queue, and PNG `checked_mul` arithmetic.
6. **Exact boundary:** Do not add framework fixes to `Wawona/Wawona` or Wawona product code to `Wawona/exact`.

## 7. Copy-Pasteable LLM Reviewer Prompt

```text
Review PR #257 on Wawona/Wawona (base: development at 353ce5a0) as a strict principal Rust systems, security, and cross-platform UI engineer.

Read docs/exact3-upgrade-review-guide.md first.

Verify:
1. crates/wawona-bridge/src/ws_bridge_impl.rs:
   - Loopback default, remote bind requires --ws-allow-remote + >=16-char --ws-token.
   - Constant-time token check, Origin validation, strict /ws/<sessionId> isolation.
   - RFC 6455 handshake, masking, RSV bits, control frame FIN/length, fragmentation cap, strict UTF-8, close codes.
   - Single writer per client with bounded latest-frame queue (size 1).
   - Zero raw keyboard/input logging; honest input_unsupported reply.
   - Sub-filter + fixed-Huffman RLE PNG encoder checked arithmetic and CRC-32 / Adler-32.
2. crates/wawona-bridge/src/bin/wawona-bridge-host.rs:
   - Preserves Ben's PR #256 #[cfg(unix)] / #[cfg(not(unix))] guards verbatim.
3. xtask/src/ui_matrix.rs:
   - Pure Rust replacement for deleted scripts/capture_ui_matrix.py.
   - Dynamic discovery (no hardcoded sim UDIDs, paths, or broad kills), OwnedChild cleanup.
   - SHA-256 artifact hashes + strict macOS codesign and otool -L / @rpath / duplicate-basename closure check.
4. docs/exact3-upgrade-review-guide.md:
   - Accurate CI root causes, pinned Exact 3 rev 5a75ea0c86, all 15 platforms.json IDs.
   - Zero em dashes (U+2014), zero word-joining en dashes, zero /nix/store references.

Output: prioritized findings (HIGH/MEDIUM/LOW) with exact file:line citations, concrete minimal patches, and a clear APPROVE / REQUEST CHANGES verdict.
```
