# Exact macOS agent grade (xtask)

Canonical rule: `Wawona/docs/agent-rules/wawona-exact-macos-run.md`.

## Tip vs product

| Path | Bundle id | Use |
|------|-----------|-----|
| Exact host-dev under `exact/target/clients/.../wawona.exact/...` | `com.aspauldingcode.wawona.exact` | `cargo xtask agent grade` / `drive` |
| Nix/Xcode product tip | `com.aspauldingcode.Wawona` | Appium / `cargo xtask tip macos` only |

`find_wawona_app` (`xtask/src/exact_host.rs`) skips client tree paths containing
`com.aspauldingcode.Wawona`.

## Mirror

Before grade, xtask mirrors the newest Exact tip to
`.build/exact/macos/Wawona.app` via `sync_exact_tip_mirror` and
`ensure_macos_exact_tip_mirrored` (`exact_agent.rs`). Refuses wrong bundle id.

## Gotchas

- Do not pipe `cargo xtask agent grade macos` through `tail`; exit code is lost.
- Sole-sidebar UI grade: Machines wide = list promote; Settings wide = catalog
  promote. Fail if a Library `sourceList` strip sits beside catalog (double
  sidebar). See `wawona-exact-contract` one-sidebar rule.

## Machine menu (context menu)

Wide Machines uses list rows, not browser cards. Open the shared popover with
`tap wwn.machines.row.<id> contextmenu` (not `tap machine-menu`). Grade chunk 1
runs `tree machine-menu` and `machine-ctxmenu` screenshot after catalog.

`cargo xtask agent grade` passes `--reset-storage` on the first chunk only
(fresh `wawona-grade-*` store). Manual drive: same when a prior session left
Present focused or a machine running.

Reindex: `nix run .#wwn-mcp -- index --only wwn-knowledge-wawona` (from `wwn-mcp`).