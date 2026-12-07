# Nix-free Cargo / xtask (migration)

Authority for cutting Wawona off NixPKGS as a **required** build entry.
Platform SDKs (Xcode, Android SDK/NDK, MSVC, a system linker) stay normal.
They are not Nix.

## Target shape

| Layer | Authority |
|---|---|
| Rust product + compositor | Cargo workspace, Smithay / wayland-rs |
| Repo operations | `cargo xtask` (`bootstrap`, `doctor`, `check`, `test`, `build`, `package`, `verify`) |
| UI chrome | Exact Contract (Expo Exact fork). Not React Native Expo app chrome |
| Domain FFI | UniFFI / `WWNCore*` as ABI glue only. Exact paints Machines/Settings |
| C / ObjC / JNI | Glue and upstream ports only |
| Prebuilt C ports | GHCR `deps.lock` slices via `cargo xtask deps get` (not `/nix/store`) |

## Owner directive (2026-12-07)

Wawona is built with Rust tools only: Cargo and `cargo xtask`. Agents do not
do Nix development here. Do not edit `flake.nix`, `flake.lock`, or any
`*.nix` file. Do not run `nix develop`, `nix build`, `nix run`, or `nix-shell`
to build, test, or verify. When a change seems to need a Nix recipe edit,
put it in xtask (`slices.rs`, `xcode.rs`, `backend.rs`, `deps.rs`) instead, or
report it as a gap.

Local lib tests without Nix (macOS):

```bash
SLICE=.deps/macosx/slice.json
PATH="$PWD/target/wawona-tools:$PATH" \
PKG_CONFIG="$PWD/target/wawona-tools/pkg-config" \
PKG_CONFIG_PATH="$(jq -r '.pkgconfig_dirs|join(":")' $SLICE)" \
RUSTFLAGS="$(jq -r '.lib_dirs|map("-L"+.)|join(" ")' $SLICE)" \
cargo test -j4 --lib --no-default-features \
  --features "smithay-protocols desktop-protocols profile-desktop-host iland-baremetal pkgconfig-ghostty-vt" \
  --no-run
# then run the printed test binary with
# DYLD_LIBRARY_PATH="$(jq -r '.lib_dirs|join(":")' $SLICE)"
```

`DYLD_LIBRARY_PATH` is needed while slice dylibs keep install names from the
store path they were built in. Fix that in the slice producer, not with Nix.

## Hard rules

1. Never require `nix develop`, `nix build`, or `nix-shell` to build or dogfood the product.
2. Never embed `/nix/store/…` paths in Sources, android, xtask, or CI product jobs.
3. The Rust crate `nix` (Unix APIs) is **not** NixPKGS. Keep the name; document it.
4. Host Wayland is Smithay / wayland-rs. Do not link C `libwayland` into the product compositor. Upstream ports (weston, niri) may keep their upstream language and C wayland client libs inside optional packages.
5. One guest runtime at a time on constrained Macs (`simctl shutdown all` / kill qemu before the next boot).

## Gates (landed)

```bash
cargo run --manifest-path xtask/Cargo.toml -- verify no-nix-store
cargo run --manifest-path xtask/Cargo.toml -- verify no-nix-shell-entry
```

## Still Nix (inventory)

- `flake.nix` / `flake.lock` and `dependencies/**/*.nix` (L0/L1 recipes, Linux packages)
- Some docs and `cargo xtask prove nix`
- Optional Linux UI discovery of `/nix/store`

Delete those only when GHCR slices + xtask package cover every former flake output.

## Validation

```bash
cargo run --manifest-path xtask/Cargo.toml -- verify no-nix-store no-nix-shell-entry no-python
cargo check --manifest-path scripts/carplay/Cargo.toml
# Product dogfood (Exact), no Nix:
cargo xtask deps get macosx   # GHCR when lock present
cargo xtask run macos
```
