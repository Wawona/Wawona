# Mac tip without Nix

Mac developers build and prove Wawona with **cargo xtask** only. The repo
has no Nix at all (`wawona-nix-free-cargo`).

```bash
cargo xtask deps get macosx          # deps.lock slices; --build rebuilds from deps.sources.toml
cargo xtask backend macosx           # Rust working tree into .build/backend/macosx
cargo xtask build macos | tip macos | run macos
cargo xtask proof mac-rootless
cargo xtask bench mac-present
cargo xtask gfx status
```

| Surface | Path |
|---|---|
| Apple/Android/Linux product app | `cargo xtask build` / Exact hosts + `.deps/<sdk>` |
| Dependency slices `.deps/*` | `cargo xtask deps get <sdk>` (prebuilt) or `--build` (from pinned sources) |
| Linux AppImage | `cargo xtask package appimage` |
| WLCS conformance | `cargo xtask ci wlcs-run` |
| Terminal standalone | Sibling Terminal checkout or in-app tip |

Flake inputs that pointed at deleted org repos (`wwn-toolchain`, `wwn-waypipe`,
`Relay`, …) stay retired. Do not restore them.

Gates: `cargo xtask verify no-nix-files no-nix-store no-nix-shell-entry`.
