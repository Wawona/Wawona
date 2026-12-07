---
name: wawona-machine-types
description: >-
  Wawona Machines are remote only: paired Linux desktops (helper) or SSH+waypipe.
  No Native Shell / VM / Container / Wasm product kinds. Use when editing machine
  editors, profile schema, connect/launch, catalog, or Exact Machines chrome.
---

# Machine types (remote only)

Rule: `wawona-remote-only` + `wawona-machine-types`.
Prose: `docs/agent-rules/wawona-remote-only.md`, `docs/machine-profiles.md`.

## User-facing kind

| Picker | Meaning |
|---|---|
| **Paired remote** | Linux computer synced via pairing helper, or advanced SSH+waypipe |

## Hard rejects

- Add/Edit rows for Native Shell, Virtual Machine, Container, Wasm
- Demo cards for local weston/niri/wasm/MicroVM
- Shell/terminal as the product north star
- On-device guest assumptions

## Do

- Empty state / Add = **Pair a computer**
- Advanced = SSH + waypipe (same remote Wayland contract)
- Present = remote Wayland into Wawona
