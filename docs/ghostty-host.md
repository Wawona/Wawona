# Wawona Terminal host

Product crate: `github.com/Wawona/Terminal` (flake `terminal`).

One terminal grid for the local shell, SSH, and the Relay guest console, on
macOS, iOS, iPadOS, tvOS, watchOS, visionOS, Android, and Linux.

**Engine:** Rust **libghostty-rs** (`libghostty-vt`, Ghostty VT core) with
UniFFI (`GhosttySurface` / `TerminalSession`). Optional C ABI: `wwn_term_*`.

**Paint contract (plan S12):** hosts consume the Rust render frame only
(`TerminalFrame` / `TerminalLine` / `TerminalSpan`, or `wwn_term_*`
viewport). Native stacks paint. Hosts never parse VT or choose the shell.

## Per-target paint matrix

| Target | Paint owner | Status |
|--------|-------------|--------|
| macOS / iOS / iPadOS / tvOS / visionOS | CoreText / SwiftUI spans (`WawonaTerminalView`, `TerminalCoreTextPresent`) | implemented |
| watchOS | SpriteKit (`WatchTerminalSpritePresent`) | implemented |
| Android | Compose (`WawonaTerminalText`) | implemented |
| Linux | GTK / Pango (`src/linux/ui/terminal/paint.rs`) | implemented |
| Exact Console hatch | `wawona-terminal` NativeView | implemented (Apple + web) |
| Exact Display | `wayland-present` (Wayland / Wasm GUI / VM Display) | implemented |
| Exact web Console | Canvas / DOM monospace from frame API | implemented (demo frame until UniFFI/wasm hatch) |

**Shell backends** (rule `wawona-terminal-shell-backend`):

- macOS, Linux, iOS Mode B, Android Mode B: system login shell on a real pty
- Mode A store/Play: Wawona PTY shell (`wawona_zsh_main` + `wwn_pty`)

Bytes also come from Relay `relay_copy_log` / SSH when attached.

**Retired (S12):** Zig `ghostty_surface_*` product paint; Metal glyph atlas
as Start/Focus primary (`TerminalMetalPresent` / `GhosttyGpuView`). Do not
grow the atlas. Exact Native Shell Terminal never mounts `wayland-present`.

libghostty / Ghostty VT is Ghostty. Copyright (c) 2024 Mitchell Hashimoto,
Ghostty contributors. MIT. https://github.com/ghostty-org/ghostty

libghostty-rs: https://github.com/uzaaft/libghostty-rs

iOS embed UX ideas from Rootshell. Copyright (c) 2026 Rootshell LLC, Kit
Knox. MIT. iOS / iPadOS: static archive. Exact product floor is 17.0. No
product `.dylib`. Published GhosttyKit (minimum OS 17) is not an input.

Toolbar keys are `ToolbarKeys`, not this repo. Relay stays the VM engine.
Plan: Terminal paint separation (S12).
