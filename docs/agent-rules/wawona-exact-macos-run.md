# Exact macOS UI: xtask run + Exact agent

Exact UI is built for agents. Control it with the **Exact agent driver**, not
macOS computer-use, osascript, or host screencapture.

## Launch (Wawona product checkout)

```bash
cargo ui                 # Contract + modules only. No libwawona. Fast UI loop
cargo xtask ui macos     # same; --no-open to rebuild tip without launch
cargo xtask run macos    # full product tip (deps + backend link)
cargo xtask run ios
cargo xtask run macos --no-rebuild
```

`cargo ui` rebuilds Exact Contract + `modules/apple` and opens the tip.
No deps slice, no `libwawona`, no UniFFI. Present / Terminal use dlsym
fallbacks. Use this for Machines/Settings chrome iteration.

`cargo xtask run macos` Exact-builds with backend then launches (same shape
as `cargo run`). `--no-rebuild` launches the existing tip only. macOS: `open`
`.build/exact/macos/Wawona.app`. iOS family: `simctl install` + `launch`
(`com.aspauldingcode.Wawona`). Override sim with `WAWONA_SIM_UDID` or
`EXACT_SIM`. Bun stays under Exact; cargo xtask is the Rust-driven entry.

## Drive / grade (Exact agent via xtask)

```bash
cargo xtask agent grade macos --rebuild

cargo xtask agent drive macos -- tree state check \
  "screenshot docs/ui-quality/history/artifacts/catalog.png" \
  "tap toolbar-settings" "clock settle"
```

xtask sets `EXACT_APP_DIR` / `EXACT_MAC_BIN` to the mirrored tip when present.
Targets are `testId`s. Never raw coordinates. Never computer-use.

### Grade tip identity and mirror (macOS)

- **Bundle id:** `com.aspauldingcode.wawona.exact` only. Not product
  `com.aspauldingcode.Wawona` (`cargo xtask tip macos` / Appium).
- **`find_wawona_app`** walks `exact/target/clients` and
  `exact/apps/wawona/target/clients` but **skips** paths under
  `com.aspauldingcode.Wawona`. A stale product tip at the repo root must not
  win over `com.aspauldingcode.wawona.exact` under the app client dir.
- **Exact bake / dep-info:** nested `EXACT_APP_DIR` builds need
  `unitDepInfo` build-script `.d` resolution and `readBuildScriptStdout`
  retries (`exact/docs/cargo-dep-info-bake.md`, commit `39e4a3751`).
- **Mirror before grade:** `sync_exact_tip_mirror` /
  `ensure_macos_exact_tip_mirrored` (`xtask/src/exact_host.rs`,
  `exact_agent.rs`) copy the newest Exact tip to
  `.build/exact/macos/Wawona.app`. Grade calls this when mirror missing or
  after `--rebuild`.
- **Exit code:** run `cargo xtask agent grade macos` directly. Never pipe through
  `tail` (hides the real exit).
- **Sole-sidebar check:** wide Machines = list promote; Settings wide = catalog
  promote. No Library `sourceList` strip beside catalog (double sidebar).
- **Machine context menu:** grade uses
  `tap wwn.machines.row.desk contextmenu`, then `tree machine-menu` and a
  `machine-ctxmenu` window screenshot. First agent chunk uses `--reset-storage`
  with the grade store name.

Docs: Exact `AGENTS.md`, `docs/start-here.md`. Skill: `wawona-exact-contract`.
`cargo xtask tip macos` stays Appium / agent-device product proof.

## Hard rejects

- Computer-use / AX screenshot of Exact chrome as the grade path
- `open …/target/clients/…/Wawona.app` or bare `bun host/apple/build.mjs` then
  hand-open for Exact UI dogfood
- `cargo xtask build macos` alone when the ask is run / grade
- agent-device / Appium as the Exact Contract chrome driver on macOS
- Grading against `com.aspauldingcode.Wawona` or unmirrored
  `target/clients/.../Wawona.app`
- `cargo xtask agent grade … | tail` (false green / hidden failure)

Skill: `wawona-exact-contract`. Cursor: `wawona-exact-macos-run`.
