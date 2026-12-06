# Nix formatting (RFC 166)

Wawona Nix sources use the **official** formatter from [NixOS/nixfmt](https://github.com/NixOS/nixfmt) (RFC 166). **`alejandra` is forbidden** in this repo.

## Flake

```nix
formatter = nixpkgs.lib.genAttrs systemsList (system: (pkgsFor system).nixfmt-tree);
```

Use **`pkgs.nixfmt-tree`** (not `nixfmt-rfc-style`, deprecated).

## Commands

| Task | Command |
|---|---|
| Format tree | `nix fmt` |
| Check tree | `nix fmt -- --check` |
| Prove floor (`flake.nix`) | `nixfmt --check flake.nix` via `cargo xtask prove nix` |
| Single file | `nix run nixpkgs#nixfmt -- path.nix` |

## Hard rejects

- `alejandra` anywhere in Wawona prove, CI, or committed formatting
- `nixfmt-rfc-style` as Wawona flake formatter

Replaces the old "no formatter floor" slice of `wawona-no-alejandra`. Skill: `wawona-nix-format`.