# Nix-less Mac tip

Mac developers build and prove Wawona with **cargo xtask** first. Nix is not
required for the host-Wayland tip, bridge, proof, bench, or Exact UI loop.

```bash
cargo xtask deps get macosx          # GHCR slices; --nix only when editing recipes
cargo xtask backend macosx           # Rust working tree into .build/backend/macosx
cargo xtask build macos | tip macos | run macos
cargo xtask proof mac-rootless
cargo xtask bench mac-present
cargo xtask gfx status
```

## What still uses Nix (fail closed; CI only until peeled)

| Surface | Nix today | Product path without Nix |
|---|---|---|
| Apple/Android/Linux **product app** | No app derivation | `cargo xtask build` / Exact hosts + `.deps/<sdk>` from GHCR |
| **Dependency slices** `.deps/*` | CI builds `.#deps-<sdk>`; local `--nix` for recipe work | `cargo xtask deps get <sdk>` from `deps.lock` (default) |
| **Linux AppImage** | `nix build .#wawona-appimage` | Linux ship only; Mac tip does not need it |
| **Gate: packages** curated matrix | `nix build` weston/ios, L0 ports, … | Not on Mac dogfood path |
| **Verification** `.nix` parse | `cargo xtask prove nix` on Ubuntu runners | Mac dev skips this lane |
| **Optional** Terminal standalone | `nix run .#terminal` | In-app tip or sibling Terminal checkout |

Flake inputs that pointed at deleted org repos (`wwn-toolchain`, `wwn-waypipe`,
`Relay`, …) stay retired. Do not restore them.

`cargo xtask prove nix` runs parse + `nixfmt --check flake.nix` + flake metadata
(statix/deadnix warn). Never alejandra (`wawona-nix-format`).

Product scripts must not require `nix develop` / `nix build` as the entry.
Gate: `cargo xtask verify no-nix-shell-entry`. Product glue must not embed
`/nix/store/...` paths. Gate: `cargo xtask verify no-nix-store`.