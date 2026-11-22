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
