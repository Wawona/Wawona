---
name: wawona-no-alejandra
description: Alejandra is forbidden on Wawona. Use nixfmt-tree (wawona-nix-format).
---

# No alejandra

1. Read `docs/agent-rules/wawona-no-alejandra.md` and skill `wawona-nix-format`.
2. **Hard reject** alejandra in xtask prove, workflows, and flake `formatter`.
3. **Use** official nixfmt / nixfmt-tree for floors and `nix fmt`.

After Nix floor edits, `rg -i alejandra` under `xtask/`, `.github/workflows/`, and `flake.nix` should only hit forbidden-policy docs, not live gates.