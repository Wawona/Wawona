# No alejandra (hard)

Wawona does **not** use [alejandra](https://github.com/kamadorueda/alejandra) for
Nix formatting in `cargo xtask prove`, Verification report, or reusable Nix
floors.

## Do

- Product build and verify through **`cargo xtask`**; shrink required Nix tooling.
- `cargo xtask prove nix`: `nix-instantiate --parse` on `*.nix`, optional statix/deadnix **warnings** on `flake.nix`, `nix flake metadata` (error). No formatter gate.
- Edit `.nix` by hand or local-only tooling; do not wire a formatter into CI to unblock tips.

## Do not

- `alejandra`, `alejandra --check`, or `nix shell nixpkgs#alejandra` in xtask, workflows, or gates.
- Grow **nixfmt** / `nix fmt --check` investment as a substitute floor. Prefer no format gate.
- Require Nix formatters for Mac `cargo xtask` dogfood (`wawona-nix-less-mac`).

## Related

`docs/agent-rules/wawona-nix-less-mac.md`, `docs/verification-matrix.md`, rule
`wawona-no-alejandra`.