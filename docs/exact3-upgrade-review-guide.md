# Wawona Exact 2 to Exact 3 Upgrade: PR Review Guide

This guide ties together Wawona's product/bridge changes in `Wawona/Wawona` with the companion framework PR in `Wawona/exact` (`feat/exact3-wawona-platforms-hermes` -> `exact3-upstream-base`). It lists all 15 targets in [platforms.json](../platforms.json), records strict Before/After UI/UX/accessibility grades, captures LLM reviewer rules, and includes a ready-to-paste LLM reviewer prompt.

## 1. Repository Boundary

- **`Wawona/Wawona` (this PR, base `development` at `353ce5a0`):**
  - `crates/wawona-bridge/src/ws_bridge_impl.rs`: pure-stdlib RFC 6455 WebSocket handshake/frame codec + stored-block BGRA-to-PNG encoder (zero new crate dependencies, zero `Cargo.lock` churn).
  - `crates/wawona-bridge/src/bin/wawona-bridge-host.rs`: optional `--ws <addr>` flag streaming committed SHM Wayland frames directly to browser `Present` `<canvas>` clients and logging incoming JSON input events (`hello`, `pointerdown`, `pointermove`, `pointerup`, `wheel`, `keydown`, `keyup`).
  - `scripts/capture_ui_matrix.py`: stdlib-only automated multi-platform screenshot & accessibility audit tool (`web_mobile`, `web_desktop`, `android`, `macos`, `ios`, `ipados`), emitting `manifest.json` + `index.html`.
  - `docs/exact3-upgrade-review-guide.md`: this tracking and LLM review guide.
- **`Wawona/exact` (companion framework PR, `feat/exact3-wawona-platforms-hermes` -> `exact3-upstream-base`):**
  - Wear OS native runtime identity (`HostFacts::platform_override` + Android `UI_MODE_TYPE_WATCH` / `FEATURE_WATCH` -> `page.platform == "wearos"`).
  - Offline Hermes lean-sys pin registry (`js/api/src/hermes.rs`, `docs/hermes-pins-wawona.md`) coexisting with default `ibex3`.
  - AsteroidOS host scaffold (`host/asteroid/`), tvOS/visionOS trial plists, CLI/schema target metadata, `docs/platforms-matrix.md`.
  - macOS `host.macos.link` dylib bundling + `Text.swift` descender clearance floor.
  - Android M3 Expressive input padding (`ExactFieldHost.kt`), corner-sliver fix (`ExactCanvasView.kt`), and toggle press support.
  - Web programmatic container outline suppression preserving WCAG `:focus-visible` (`web/src/output.rs`).
- **Staged locally (not yet moved from Exact 3 staging copy):** `exact3-port/apps/wawona/` (`app.contract`, `app.ts`, `modules/wawona-present/`) stays out of `Wawona/exact` and will replace Exact 2's `apps/wawona/` once iOS/iPadOS `module_link` and remaining HIGH UI findings close.
- **Unrelated local state preserved:** The detached `Wawona/Wawona` dev checkout (`9c5350d8`, 311 dirty entries), read-only `exact` (Exact 2), and `wawona-deps-src` are untouched. This PR was created from a clean worktree on `origin/development` (`353ce5a0`).

## 2. Complete 15-Target Platform Matrix (`platforms.json`)

Every ID in `platforms.json` is listed with build, UI audit, and product/compositor status kept strictly distinct.

| Target ID | Label | Exact 3 Host | UI Audit Grade (Before -> After) | Compositor / Transport Status | Primary Open Gap |
| --- | --- | --- | --- | --- | --- |
| `macos` | macOS | `host/macos` | `D+` -> `C+` (`detail`/`edit`), `B+` (`input`), `D` (`display`/`tags`) | `Wawona.app` builds, signs, bundles `libwawona.framework` | `F05` AppKit footer descender clip; `F09` launch split sidebar |
| `ios` | iOS | `apple/` | `D` (Dec 21 Exact 2 sim only) | Static `libwawona.a` built; Exact 3 sim link blocked | `F02` `apple/stamp/src/classify.rs:450,578,801` (`module_link: false`) |
| `ipados` | iPadOS | `apple/` | `D` (Dec 21 Exact 2 sim only) | Same Exact 3 sim link blocker as `ios` | `F02` `module_link: false` |
| `android` | Android | `android/` | `C-` (`edit`), `A-` (`settings`), `D` (`input`/`tags`), `C` (tablet) | `SurfaceView` + honest `Attach Compositor` HUD | `F03` `unnamedButtons`, `F04` raw `<select>` values, `F07` tablet split, real `libwawona.so` JNI slice |
| `wearos` | Wear OS | `android/` (`host.android.wear`) | `F (1.0)` -> **`A- (9.0)`** (`454x454`) | Pure black watch UI, 3 machine cards above fold | Rotary crown scroll and Wear tiles |
| `web` | Web | `web/` | `C+`/`C` -> **`A-`** (`mobile` detail/settings/input/present, `desktop` edit/present) | Live native Rust WS E2E verified (`wawona-bridge-host --ws`, exact center pixel `[59,130,246,255]`, 6 input events, 0 console/HTTP errors) | Desktop 2-pane split layout |
| `windows` | Windows | `host/windows` | NOT RUN | Tested separately on PR #256 (`cursor/windows-native-wayland-present`) | Windows host MSVC packaging + Hermes pin |
| `linux` | Linux | `host/linux` | NOT RUN | Headless Exact 3 crate exists | `cli/src/ops/linux/providers.rs:142` (`local/*` + `app.ts`/`app.ibc`) |
| `asteroidos` | AsteroidOS | `host/asteroid` | NOT RUN | Scaffolded (`240x240` round viewport, `cargo check` pass) | Qt6/QML native shell + Hermes pin |
| `watchos` | watchOS | Planned (`apple/watchos`) | NOT RUN | Trial plist/Swift under `host/trials/watchos` | Dedicated Exact 3 presenter + Scope 2 Hermes |
| `tvos` | tvOS | Planned (`apple/tvos`) | NOT RUN | Trial plist under `host/trials/tvos`; Hermes sim pin published | Focus Engine presenter + CLI wiring |
| `visionos` | visionOS | Planned (`apple/visionos`) | NOT RUN | Trial plist under `host/trials/visionos`; Hermes aliased to iOS sim | Spatial presenter + CLI wiring |
| `carplay` | CarPlay | Planned (`apple/carplay`) | NOT RUN | Template-only (`CPListTemplate`, zero freeform UI) | `EXACT_CARPLAY=1` renderer |
| `android_auto` | Android Auto | Planned (`android/auto`) | NOT RUN | Car App Library templates only | `EXACT_ANDROID_AUTO=1` renderer |
| `external_display` | External display | Planned (`apple/external`) | NOT RUN | Paint-only secondary scene delegate | Primary owns input; secondary scaling |

## 3. Finding Closure Summary (Strict Zero-Inflation Rubric)

Any screen with an active HIGH escalation trigger is capped at `D` max.

| ID | Severity | Status | Evidence |
| --- | --- | --- | --- |
| F01 (Wear OS identity) | HIGH | **FIXED** | `page.platform == "wearos"` via `UI_MODE_TYPE_WATCH` / `FEATURE_WATCH`; visually confirmed `A- (9.0)` |
| F06 (Web `unnamedButtons=10`) | HIGH | **FIXED** | `SettingsCatalogList` `aria-label`; `unnamed=0` on all 14 Web screens |
| F08 (Android `Summary` padding + slivers) | HIGH | **FIXED** | `ExactCanvasView.kt:982`, `ExactFieldHost.kt:1006-1030` |
| F10 (Web blue outline + `/settings` hub) | MEDIUM | **FIXED** | `output.rs:123` (`div[tabindex='-1']:focus`) + compact `openSettings` |
| F11 (Platform capability filtering) | MEDIUM | **FIXED** | `Desktop` macOS-only; `Swap Command and Option` Apple-only; touch toggles hidden on macOS |
| F12 (Switch accent consistency) | MEDIUM | **FIXED** | Unified Settings sections to `-exact-system-blue` |
| F13 (`↑`/`↓` + `Create Tag` pill) | MEDIUM | **FIXED** | `symbol:forward-chevron` + rounded pill `Create Tag` |
| F14 (macOS `"Remote machine"` vs `"• Local"`) | MEDIUM | **FIXED** | `Organization.swift` shows `"Local container"` + `shippingbox` |
| F07 (Android Tablet search & split) | HIGH | **PARTIAL** | Search pill visible; 2-pane split open |
| F09 (macOS/Web 2-pane split) | MEDIUM | **PARTIAL** | `Remove Machine...` width fixed on Web; `navigationSplit="split"` open |
| F03 (Android `unnamedButtons`) | HIGH | **OPEN** | `machines`/`edit`: 2; `settings_tags`: 8 (template `aria-label` on image buttons) |
| F04 (Android raw `<select>` labels) | HIGH | **OPEN** | Core scene writer sends `<option>` `value` instead of caption text |
| F05 (macOS footer descender clip) | HIGH | **OPEN** | AppKit footer frame height still clips 2-3px |
| F02 (iOS/iPadOS Exact 3 `module_link`) | HIGH | **BLOCKED** | `apple/stamp/src/classify.rs:450,578,801` |

## 4. Mandatory LLM Reviewer Rules

1. **Wawona-owned code is Rust:** `crates/wawona-bridge/src/ws_bridge_impl.rs` is pure stdlib Rust with zero new crate dependencies; `scripts/capture_ui_matrix.py` is strictly dev/audit tooling (not shipped product code).
2. **No em dashes / no Nix:** Reject em dashes (U+2014), word-joining en dashes, and `/nix/store` path references.
3. **No fake compositor pixels:** Never claim a target is live without real transport/frame evidence. Web E2E used `wawona-bridge-host --ws` + `SharedPool` (`ShmArgb8888`) -> PNG -> `<canvas>` readback (`[59, 130, 246, 255]`). Android honestly reports `libwawona.so not packaged` on its mounted `SurfaceView`.
4. **Platform-native standards:**
   - Apple: HIG + Accessibility (`44pt` targets, `NavigationSplitView`, SF Symbols, Dynamic Type, VoiceOver, descender clearance).
   - Android / Wear OS: Material Design 3 Expressive + Accessibility (`48dp` targets, `contentDescription` on every icon button, Material Icons only, `12dp+` rounded fields, human-readable labels, OLED black round watch UI).
   - Web: WCAG 2.2 AA (`:focus-visible` on interactive controls, 0 unnamed buttons, 0 console/HTTP errors).
5. **Security audit focus for `ws_bridge_impl.rs`:** check RFC 6455 handshake validation, frame length limits / overflow checks, malformed UTF-8 / JSON input handling, PNG encoder stride/bounds multiplication (`checked_mul`), and DoS/slow-client backpressure.
6. **Exact boundary:** Do not add framework fixes to `Wawona/Wawona` or Wawona product code to `Wawona/exact`.

## 5. Copy-Pasteable LLM Reviewer Prompt

```text
Review this PR on Wawona/Wawona (base: development at 353ce5a0) as a strict principal Rust systems, security, and cross-platform UI engineer.

Read docs/exact3-upgrade-review-guide.md first.

Verify:
1. crates/wawona-bridge/src/ws_bridge_impl.rs:
   - RFC 6455 handshake (Sec-WebSocket-Key SHA-1 + Base64, header limits, CRLF parsing).
   - Frame decoder bounds checks (payload len 126/127, integer overflow, max frame cap, masking, fragmented/close/ping handling).
   - Stored-block PNG encoder (BGRA -> RGBA, stride/width/height checked arithmetic, Adler-32 / CRC-32 correctness, zero panics on truncated/zero-size SHM buffers).
   - Broadcast hub concurrency (Mutex poisoning, disconnected client cleanup, slow-client blocking).
   - No unsafe code unless strictly justified.
2. crates/wawona-bridge/src/bin/wawona-bridge-host.rs:
   - --ws flag parsing, checked_mul(stride, height) before pool.read_shm_region, clean shutdown/error handling, zero regressions when --ws is omitted.
3. scripts/capture_ui_matrix.py:
   - Stdlib-only, clean subprocess cleanup (never kills unrelated PIDs), truthful build provenance labels (never mislabels Exact 2 simulator builds as Exact 3), safe temp dir handling.
4. docs/exact3-upgrade-review-guide.md:
   - All 15 platforms.json IDs present and accurately labeled (FIXED / PARTIAL / OPEN / BLOCKED / NOT RUN).
   - Zero em dashes (U+2014), zero word-joining en dashes, zero /nix/store references.

Output: prioritized findings (HIGH/MEDIUM/LOW) with exact file:line citations, concrete minimal patches, and a clear APPROVE / REQUEST CHANGES verdict.
```
