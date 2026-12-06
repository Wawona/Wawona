---
name: wawona-no-alejandra
description: Never alejandra or prove-time Nix format gates; prefer cargo xtask and shrink Nix CI.
---

# No alejandra

Before touching `cargo xtask prove nix`, `.github/workflows/nix-repo-floor.yml`, or Nix floor docs:

1. Read rule doc `docs/agent-rules/wawona-no-alejandra.md` (mirror: `.cursor/rules/wawona-no-alejandra.mdc`).
2. **Hard reject** alejandra in xtask prove, verify, and workflows.
3. Do not replace alejandra with nixfmt/`nix fmt --check` in those floors unless the user explicitly asks for a formatter gate.
4. Product paths: `cargo xtask` + `wawona-nix-less-mac` + `cargo xtask verify no-nix-store no-nix-shell-entry`.

After changing Nix floors, `rg -i alejandra` under `xtask/`, `.github/workflows/`, and `docs/verification-matrix.md` should be clean (forbidden mentions in agent rules only). Do not grow nixfmt investment as a substitute floor.