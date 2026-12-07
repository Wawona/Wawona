# Nix-free tree (Rust build tools only)

Wawona builds with Cargo and `cargo xtask`. There is no Nix in this
repository: no `flake.nix`, no `flake.lock`, no `*.nix` file, no Nix
workflow, and no `nix` command in a script, workflow, recipe, or product
string. Platform SDKs (Xcode, Android SDK/NDK, MSVC, a system linker)
stay normal host tools. They are not Nix. The slice producer compiles
pinned sources with the slice's own clang; no meson, cmake, or pkg-config.

## Owner directive (2026-12-07)

Wawona no longer uses Nix, nixpkgs, Nix flakes, Nix tooling, or Nix
infrastructure. Every former flake output has a `cargo xtask` replacement.
When a change seems to need a Nix recipe, put it in xtask instead.

## Replacements

| Former Nix surface | Rust replacement |
|---|---|
| `.#deps-<sdk>` slice derivations | `cargo xtask deps get <sdk> --build` (sources pinned with sha256 in `deps.sources.toml`) |
| Prebuilt slices | `cargo xtask deps get <sdk>` from `deps.lock` |
| Path crates (`terminal`, `toolbar-keys`) | `cargo xtask deps get src` |
| `.#wawona-appimage` | `cargo xtask package appimage` (appimagetool pinned in `toolchain.toml`) |
| `.#wlcs` | `cargo xtask ci wlcs-run` (wlcs version and sha256 in `toolchain.toml`) |
| `nix run .#xcodegen` | Exact bun hosts via `cargo xtask build` (no committed Xcode project) |
| `nix run .#terminal` | Sibling Terminal checkout or in-app tip |
| `cargo xtask prove nix` | Removed |
| `use flake` in `.envrc` | `.envrc` only sources the ignored `.envrc.local` |

## Hard rules

1. Never add a `*.nix` file, `flake.nix`, or `flake.lock`.
2. Never call `nix`, `nix-build`, `nix-shell`, `nix-instantiate`, or
 `nix-store` from a script, workflow, xtask, or product code.
3. Never embed `/nix/store` paths anywhere in tracked files.
4. Never reintroduce a FlakeHub, Cachix, or setup-nix CI step.
5. The Rust crate `nix` (Unix APIs) is **not** Nix the package manager. Keep it.
6. Host Wayland is Smithay / wayland-rs. Upstream ports keep their language.

## Gates

```bash
cargo xtask verify no-nix-files no-nix-store no-nix-shell-entry no-python
```

`no-nix-files` refuses any tracked or untracked non-ignored `*.nix`,
`flake.nix`, or `flake.lock`. `no-nix-store` refuses `/nix/store`.
`no-nix-shell-entry` refuses Nix command invocations. Prose in `*.md`
and the gate sources under `xtask/src/verify/` may name Nix. Verification
report runs the three Nix gates as **Check: Nix-free tree**.

## Local loop (macOS)

```bash
cargo xtask deps get macosx
cargo xtask backend macosx
cargo xtask run macos
```

Slice dylibs that still carry install names from an old store path load
through `xtask/src/macho.rs` rewrites until every slice is rebuilt with
`deps get <sdk> --build`. Fix install names in the slice producer.
