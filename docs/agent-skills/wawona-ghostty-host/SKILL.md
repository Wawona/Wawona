---
name: wawona-ghostty-host
description: Wawona Terminal = Rust libghostty-rs + UniFFI + native UI (Wawona/Terminal). Open when editing Terminal VT, paint hosts, shell backend, or retiring Metal atlas / Zig surface.
---

# Wawona Terminal host

## Shape

**Rust** `github.com/Wawona/Terminal` (flake `terminal`) on **libghostty-rs**
(`libghostty-vt`). **UniFFI** to Swift/Kotlin. **Native UI** paints the
Rust render frame (plan S12). Shell backend is separate
(`wawona-terminal-shell-backend`).

| Tree | Role |
|------|------|
| `Wawona/Terminal` | Product: VT, encode, selection, frame, tabs, UniFFI |
| `Terminal/apple/Terminal` | SwiftUI / AppKit / UIKit CoreText span paint + input |
| `TerminalCoreTextPresent` | Product Apple cell paint (CoreText). macOS Start/Focus |
| `WawonaTerminalView` | Span / cell SwiftUI host. `prefersMetalPresent` default **false** |
| `GhosttySurfaceHost` | Thin macOS wrapper → CoreText present (Zig name debt) |
| `TerminalMetalPresent` / `GhosttyGpuView` | Quarantined atlas. Do not grow |
| Watch `WatchTerminalSpritePresent` | SpriteKit present (no Metal) |
| Exact `wawona-terminal` | Console hatch. Never `wayland-present` for Native Shell |
| `ToolbarKeys` | Soft keys where supported |
| Rootshell `vendor/rootshell` | UX reference only. Not a product dep |

## Dogfood (Nix only, macOS)

```bash
cd /Users/8amps/Wawona/Wawona
nix run .#terminal --override-input terminal path:/Users/8amps/Wawona/Terminal
# In-app tip:
WAWONA_TEST_REBUILD=1 eval "$(cargo xtask tip macos)"
# Exact Console:
cargo xtask run macos
```

**Never** Vision Pro / visionOS for Terminal unless the task is visionOS.
**Never** `/Applications/Wawona.app`.

## Do

- Query `ghostty-host.md` / rule `wawona-ghostty-host` before paint changes.
- Keep Exact product iOS floor **17.0**. Static only on Apple-mobile.
- System shell vs Wawona PTY via Rust resolver. Never hardcode in hosts.
- Prefer CoreText / Compose / Pango / SpriteKit from the Rust frame.

## Do not

- GhosttyKit XCFramework in store IPA.
- Grow the Metal atlas or claim it as product Present.
- Second homemade VT.
- New Zig `ghostty_surface_*` product paint (`Wawona/Ghostty` archived).
- Fake Native Shell Terminal with Exact `wayland-present`.

## Rules

`wawona-ghostty-host`, `wawona-terminal-shell-backend`,
`wawona-platform-targets` §14, `wawona-ios-min-os`,
`wawona-nix-fresh-build`, `wawona-rust-first`, `wawona-exact-forced`.
