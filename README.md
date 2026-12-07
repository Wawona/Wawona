# Wawona

[![Gate: packages (Linux/Android)](https://github.com/Wawona/Wawona/actions/workflows/nix.yml/badge.svg?branch=development&event=push&job=build-linux)](https://github.com/Wawona/Wawona/actions/workflows/nix.yml)
[![Gate: packages (macOS/iOS)](https://github.com/Wawona/Wawona/actions/workflows/nix.yml/badge.svg?branch=development&event=push&job=build-macos-x86_64)](https://github.com/Wawona/Wawona/actions/workflows/nix.yml)

**Wawona** is a Rust Wayland compositor that presents on foreign hosts (macOS,
iOS family, Android, Linux, and more via Exact hosts). One job today:
**host Wayland** plus an own guest bridge. ExactUI launches apps from a shared
Contract.

<div align="center">
  <img src="gallery/wawona_nested_plasma.png" alt="Wawona - Wayland Compositor Preview 1" width="800"/>
  <details>
    <summary>More previews</summary>
    <img src="gallery/wawona_nested_xfce.png" alt="Wawona - Wayland Compositor Preview 2" width="800"/>
    <img src="gallery/wawona_nested_cosmic.png" alt="Wawona - Wayland Compositor Preview 3" width="800"/>
  </details>
</div>

> Product pivot: [`docs/agent-rules/wawona-host-wayland.md`](docs/agent-rules/wawona-host-wayland.md),
> [`docs/agent-rules/wawona-remote-only.md`](docs/agent-rules/wawona-remote-only.md).
> Mission prose: [wawona-mission-and-architecture.md](docs/wawona-mission-and-architecture.md).
> Usage: [docs/usage.md](docs/usage.md). Platforms: [`platforms.json`](platforms.json).

### What can you do with Wawona?

- **Host Wayland surfaces natively.** Smithay compositor + platform present
  (IOSurface / Metal on Apple, and the documented Android / Linux paths).
- **Launch apps through ExactUI.** Chrome comes from the Exact Contract
  (`../exact/apps/wawona`), not a second handwritten Machines tree.
- **Attach external guests.** Apple Container, UTM, or Colima via
  `wawona-bridge` and a guest agent. Not Relay VM/wasm as the product engine,
  and not waypipe-rs as the required transport.
- **Keep Mode A working on macOS.** In-window present stays required. Mode B
  Desktop Replacement is optional, SIP-off, desktop-host only.

Historical copy about bundled on-device zsh, Relay VMs/containers/wasm, and
Settings → Waypipe as the north star is **superseded** by the pivot docs above.
Schema fields may still load old profiles; see [machine-profiles.md](docs/machine-profiles.md).

### How do I build this?

Darwin needs **Xcode 27** (SDK). Rust via `rust-toolchain.toml`. Sibling Exact
checkout + Bun for Exact hosts. Nix is optional for local C-slice rebuilds;
day-to-day Apple/Android tips are `cargo xtask` + GHCR `.deps`.

```bash
cargo xtask setup-sdk                         # Apple mobile SDK seed when needed
cargo xtask deps get macosx iphonesimulator   # prebuilt dependency slices
cargo xtask ui                                # Exact Contract chrome loop
cargo xtask run macos                         # product tip when Exact + backend wired
cargo xtask proof mac-rootless                # fail-closed freshness proof
cargo xtask gate bridge                       # bridge + Mac tip shaped gate
```

iOS device IPA (Rust host, ldid): `cargo xtask deps slim-iphoneos` then
`cargo xtask ios-dev` (slim wayland/xkb/pixman/epoll/iland only; never fat
Nix `iphoneos`). See
[`docs/agent-rules/wawona-ios-rust-host.md`](docs/agent-rules/wawona-ios-rust-host.md).

More: [Compilation Guide](docs/compilation.md).

### How do I install Wawona on macOS?

Download `Wawona-{calver}-macOS-arm64.dmg` from
[GitHub Releases](https://github.com/Wawona/Wawona/releases) when published, or
from a checkout:

```sh
cargo xtask build macos --release
cargo xtask install
```

`cargo xtask uninstall` removes it. Flake wrappers may still forward to the
same commands while Nix remains for CI slices.

### Why Nix still exists

Nix builds cross C libraries and Linux packaging in CI. Contributors normally
consume prebuilt slices (`cargo xtask deps get`). The allowlisted flake tree is
inventoried by nix-free gates; it is not deleted while slices still need it.
See `docs/agent-rules/wawona-nix-free.md` when present, and `cargo xtask verify
--list`.

### Contributing & Supporting

Build setup: [Compilation Guide](docs/compilation.md). Agent orientation:
[`AGENTS.md`](AGENTS.md).

Wawona is a large undertaking. Support through code, issues, ideas, or
donations helps it continue.

**Donate:** [Ko-fi](https://ko-fi.com/aspauldingcode)

**Discord:** https://discord.gg/wHVSV52uw5

### License

This project is licensed under the MIT License. See [LICENSE](LICENSE).

Third-party dependencies use MIT, Apache 2.0, BSD, MPL-2.0, LGPL, or GPL as
applicable. See [Third-Party Licenses](docs/THIRD_PARTY_LICENSES.md) and
[NOTICE.example](NOTICE.example).
