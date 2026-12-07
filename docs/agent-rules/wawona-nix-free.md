
# Nix-free (Rust build tools only)

Owner directive (2026-12-07): Wawona no longer uses Nix, nixpkgs, Nix
flakes, Nix tooling, or Nix infrastructure. Every build, slice, package,
and CI step is `cargo xtask`. This rule **overrides** any `nix build`,
`nix run`, `.#<attr>`, `flake input`, `use flake`, or FlakeHub text that
remains in another rule or skill. Treat that text as obsolete.

## Replacements

| Former Nix surface | Use |
|---|---|
| `.#deps-<sdk>` / `--nix` slices | `cargo xtask deps get <sdk> --build` (sha256 pins in `deps.sources.toml`) |
| Prebuilt slices | `cargo xtask deps get <sdk>` (`deps.lock`) |
| Path crates | `cargo xtask deps get src` |
| `.#wawona-macos` / `nix run .#wawona-macos` | `cargo xtask run macos` / `cargo xtask build macos` |
| `.#wawona-ios-sim` and other app attrs | `cargo xtask build <target>` / `cargo xtask tip <platform>` |
| `.#wawona-appimage` / `.#wawona-linux` | `cargo xtask package appimage` |
| `.#wlcs` | `cargo xtask ci wlcs-run` (pin in `toolchain.toml`) |
| `nix run .#xcodegen` | Exact bun hosts via `cargo xtask build` (no committed Xcode project) |
| `nix run .#terminal` | Sibling Terminal checkout or in-app tip |
| `nix run .#install` | `cargo xtask install` |
| `use flake` in `.envrc` | `.envrc` sources only the ignored `.envrc.local` |

## Hard rejects

- Any `*.nix`, `flake.nix`, or `flake.lock` in the tree
- `nix`, `nix-build`, `nix-shell`, `nix-instantiate`, `nix-store` from a
 script, workflow, xtask, or product code
- `/nix/store` paths in tracked files
- FlakeHub, Cachix, Attic, or setup-nix CI steps
- Proposing a Nix recipe for a new dependency (write an xtask recipe)

The Rust crate `nix` (Unix APIs) is not Nix the package manager. Keep it.
Sibling repos outside Wawona (`wwn-vphone` lab) are out of this gate.

## Gates

```bash
cargo xtask verify no-nix-files no-nix-store no-nix-shell-entry no-python
```

Canonical: `Wawona/docs/agent-rules/wawona-nix-free-cargo.md`.
