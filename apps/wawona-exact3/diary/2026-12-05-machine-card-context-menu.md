# Machine card context menu

## Rough

Right-click / long-press on a Machines card (or sidebar row) opens a native
context menu (LLP 1021 `contextPopover`). Matches product Start / Focus /
Stop / Edit / Delete. More (`symbol:more`) opens the same menu.

## Menu items

| When | Items |
|---|---|
| Idle (`not aimedRunning`) | Start, Edit, Delete, Open Present |
| Running | Focus, Stop, Edit, Delete (disabled), Open Present |

## Contract

- `state aimedMachine` + `aimMachine(id)` on `contextmenu`
- Shared `column id="machine-menu" popover role=menu` inside Machines route
- `MachineCard` + `MachineSidebarRow`: `contextPopover="machine-menu"`
- Hidden root tablist (`wawona-root-tabs`) links `panel-*` (gear-cover; no
  Machines\|Settings strip)
- Portable `symbol:*` only. no-tells clean.

## Check

```bash
./target/debug/contract build apps/wawona/app.contract --errors-only
bun scripts/no-tells.mjs apps/wawona/app.contract
# Exact agent (macOS tip), after host assemble. Wide layout uses list rows.
cargo xtask agent drive macos -- --reset-storage \
  "tap wwn.machines.row.lab contextmenu" "clock settle" "tree machine-menu"
```

## Proof (2026-12-05)

- Contract plan bake: green (0 errors).
- no-tells: clean.
- Tip: `bun host/apple/build.mjs wawona-apple` →
  `apps/wawona/target/clients/…/macos/Wawona.app` (Present stub +
  HeaderPrimaryTabsMac `segments`/`tabs`/`accessibleName`; VideoArm
  missing `#endif` after concurrent edit).
- Exact agent (idle menu: Start / Edit / Delete / Open Present):
  - wide `1100x760`: `tap wwn.machines.row.desk contextmenu` →
    `diary/artifacts/2026-12-05-machine-ctxmenu-wide.png`
  - compact `420x900`: `tap wwn.machines.card.desk contextmenu` →
    `diary/artifacts/2026-12-05-machine-ctxmenu.png`
