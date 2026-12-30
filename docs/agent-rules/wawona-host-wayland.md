# Wawona host Wayland (product pivot)

**One job:** Wayland compositing on a foreign host. Launch individual Wayland
apps as native host surfaces. ExactUI is the universal launcher chrome only.

## Apple OS longevity (North Star)

[Apple OS longevity and native UI fidelity](wawona-apple-os-longevity.md)
is binding across both modes. Preserve the Mode B iOS/iPadOS 13.0-to-latest
target independently of the evolving Mode A store floor. Every supported
OS must receive its own stock-native, density and functional verification;
retired simulators are explicit evidence blockers, never a silent drop.

## Product

| In scope | Out of scope |
|---|---|
| Smithay / Rust Wayland core | Relay / Wawona VM CPU |
| Rootless macOS `NSWindow` + IOSurface | `wwn-containers` engine |
| Wawona guest bridge (own protocol) | wasm / `wpm` / WASIX / Wasmer |
| External guests: Apple Container, UTM, Colima | waypipe-rs as required transport |
| Forced Vulkan ICD + Zink for GL | User backend pickers |
| Store Mode A on non-mac Apple | Shipping QEMU/UTM as Wawona engine |

## Graphics (no knobs)

| Host OS | Vulkan ICD | OpenGL / EGL |
|---|---|---|
| Apple OS 26+ | KosmicKrisp only | Zink → Vulkan → KK |
| Apple OS &lt; 26 | MoltenVK only | Zink → Vulkan → MVK |
| Android / Linux / Windows | system Vulkan | Zink → Vulkan |

Never link KK and MVK in the same artifact. Prefer Vulkan at all costs.
macOS present: IOSurface zero-copy into per-toplevel `NSWindow` +
`CAMetalLayer`, present off the main thread (virland-speed path).

## Guests

Profiles launch Linux Wayland apps via **external** runtimes only. Prefer
Apple Container on Apple silicon macOS 26+. UTM / Colima when needed.
Transport is `wawona-bridge` + `wawona-guest-agent`, not waypipe wire.

## Proof (fail closed)

Mac claims need artifacts under `.agent-device/test-artifacts/mac-proof/`
and `mac-bench/`:

- `cargo xtask proof mac-rootless`
- `cargo xtask bench mac-present`

Freshness probe (frame counter pixel) must be strictly increasing.
Screenshot-only green is rejected.

## Build / automation (virland-shaped)

Mac tip: `cargo` + Apple CLT + `ldid`. No Nix required. Mesa KK/MVK via
`cargo xtask gfx`. Exact chrome: ExactUI / `cargo xtask ui`.

```bash
make host                 # bridge + xtask
make smoke                # host sock + guest freshness + proof
make gate-macos           # cargo xtask gate macos
./scripts/wawona-bridge/start-host.sh
./scripts/wawona-bridge/start-guest.sh   # in guest / container
cargo xtask gate bridge
cargo xtask ship matrix
cargo xtask ship downloads-manifest
```

CI: `.github/workflows/host-wayland.yml`. Ship matrix:
`docs/agent-rules/wawona-ship-channels.md`.

## Retired org repos

Archived on GitHub (read-only). Permanent delete needs `gh` `delete_repo`
scope: `scripts/delete-retired-org-repos.sh`.

`wwn-ssh`, `wwn-waypipe`, `wwn-uutils-rs`, `wwn-toolchain`, `wwn-fastfetch`,
`Relay`, `Terminal`, `Ghostty`, `wwn-sileo-android`.

## Product chrome

ExactUI is the **machine profile GUI** (Machines / Settings). No in-app
Terminal, no bundled shell CLIs (zsh / uutils / fastfetch). Guests bring
userland. Supported platforms may still ship **Wawona CLI** for machine
control (`cargo xtask install` wrappers), not as a shell toolbox.

## Hard rejects

- Relay / wasm / waypipe-rs as product dependencies
- Bundled `coreutils` / uutils / fastfetch / in-app terminal in the product
- Shipping a product Terminal / Ghostty / Native Shell keep-set
- User-selectable GL/VK/ANGLE backends
- Single Present chrome as the only macOS window for app toplevels
- Claiming Mac speed without proof/bench artifacts
- Re-adding deleted/archived org repos as live flake inputs

Cursor: `wawona-host-wayland`. Skill: `wawona-host-wayland`.
