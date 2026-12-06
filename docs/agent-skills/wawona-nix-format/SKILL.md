---
name: wawona-nix-format
description: Official nixfmt / nixfmt-tree (RFC 166) for Wawona Nix. Alejandra is forbidden.
---

# Nix format (nixfmt, not alejandra)

Read `docs/agent-rules/wawona-nix-format.md` before `.nix`, prove nix, or Nix CI floors.

## Do

- Flake `formatter`: `nixfmt-tree` per `systemsList`
- `nix fmt` / `nix fmt -- --check`
- `cargo xtask prove nix`: `nixfmt --check flake.nix` (error)

## Never

- `alejandra` on Wawona
- `nixfmt-rfc-style` on the Wawona flake

Related: `wawona-direnv-nix`, `docs/verification-matrix.md`.