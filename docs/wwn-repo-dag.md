# Wawona repo DAG (host-Wayland pivot)

After the host-Wayland pivot, Wawona no longer consumes the old L0–L3′ Nix
substrate graph for the Mac tip.

## Live product

| Layer | Repo | Role |
|---|---|---|
| L4 | `Wawona/Wawona` | Compositor + ExactUI + bridge crates |
| Host UI | Exact (sibling) | Machines / Settings chrome |
| Graphics recipes | Mesa / MoltenVK via `cargo xtask gfx` | Forced ICD |
| Catalog (optional) | `repo.wawona.io` | Deb/wasm catalogs may remain; not Machines product |

## Deleted (do not restore as flake inputs)

- `wwn-ssh`, `wwn-waypipe`, `wwn-uutils-rs`, `wwn-toolchain`, `wwn-fastfetch`
- `Relay`, `Terminal`, `Ghostty`, `wwn-sileo-android`

## Build

Mac tip is **nix-less**: `cargo` + Apple CLT. See
`docs/agent-rules/wawona-host-wayland.md` and `wawona-nix-less-mac.md`.

Flake may remain only as a legacy/stub notice. Do not re-add deleted edges.
