# No alejandra (hard)

Wawona does **not** use [alejandra](https://github.com/kamadorueda/alejandra) for
Nix formatting anywhere in this repo.

## Use instead

Official **nixfmt** / **nixfmt-tree** (RFC 166). See `docs/agent-rules/wawona-nix-format.md`
and skill `wawona-nix-format`.

## Hard rejects

- `alejandra`, `alejandra --check`, or `nix shell nixpkgs#alejandra` in xtask, workflows, or gates
- Committing alejandra-shaped `flake.nix` to green CI

## Related

`wawona-nix-format`, `docs/verification-matrix.md`.