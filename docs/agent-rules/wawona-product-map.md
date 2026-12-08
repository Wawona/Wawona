# Wawona product map (host Wayland pivot)

Mixing product surfaces in code, docs, UI, or packaging is a bug.

| Product | What it is | Not |
|---|---|---|
| **Wawona compositor** | Foreign-host Wayland compositor (Smithay core). Rootless native windows on macOS (IOSurface). Metal / AHB / native present on other targets. | VM engine; wasm Runtime; Desktop DE |
| **Wawona bridge** | Own guest↔host transport (`wawona-bridge` + `wawona-guest-agent`). Shared buffer pool + control socket. | waypipe-rs; Relay; Spice |
| **ExactUI Machines** | Machine profile GUI: profiles that start Wayland apps via external runtimes | Protocol/present; in-app Terminal; shell CLI toolbox |
| **Wawona CLI** | Machine-control wrappers on supported platforms (`wawona` host PATH) | Bundled fastfetch/uutils/zsh as product CLIs |

Canonical: `docs/agent-rules/wawona-host-wayland.md`.

## Mode A vs Mode B (Apple)

| | **Mode A** | **Mode B** (parked this pivot) |
|---|---|---|
| Who | App Store / TestFlight / Play / store-shaped | TrollStore / Sileo / SIP-off desktop-host |
| Ship | Store IPA/AAB; notarized macOS | Outside store only |
| Copy | Never mention jailbreak / JIT in store UI | Website may document later |

Non-mac Apple stays store-compliant present (Metal in-app). macOS may use
IOSurface zero-copy tricks freely.

## Machines profiles

Profiles describe **how to start a Wayland app**:

- Runtime: `apple-container` | `utm` | `colima` | `ssh-socket` | `local`
- Image / command / env
- Presentation: rootless (default on macOS) or desktop (nested compositor)

No Native Shell | VM | Container product kinds. No on-device wasm machine.

## Graphics

Forced ICD by OS version. Zink for GL. See `wawona-host-wayland`.

## Hard rejects

- Call ExactUI the compositor / protocol bridge
- Ship Relay / wasm / waypipe-rs as required product paths
- Ship in-app Terminal / Native Shell / fastfetch / uutils as product keep-set
- User-selectable graphics backends
- Re-add deleted org repos as live flake inputs
- Treat Apple Container / UTM as Wawona-owned hypervisor product
