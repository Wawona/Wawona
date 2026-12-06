# Nix-less Mac tip

Mac developers build and prove Wawona with **cargo only**. Nix is not required
for the host-Wayland tip, bridge, proof, or bench loop.

```bash
cargo test --manifest-path crates/wawona-bridge/Cargo.toml
cargo build --manifest-path crates/wawona-guest-agent/Cargo.toml --release
cargo xtask proof mac-rootless
cargo xtask bench mac-present
cargo xtask gfx status
```

Exact chrome: `cargo xtask ui` / `cargo xtask run macos` when Exact checkout
is present.

Flake inputs that pointed at deleted org repos (`wwn-toolchain`, `wwn-waypipe`,
`Relay`, …) are retired. Do not restore them.

`cargo xtask prove nix` does not run alejandra or other Nix formatters. See
`wawona-no-alejandra`.
