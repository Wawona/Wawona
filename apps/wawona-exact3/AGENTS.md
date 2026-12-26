# Wawona Exact UI app

Product Machines / Settings chrome for Wawona. Exact framework checkout is the
sibling at `../../../exact` (linked as `.exact/checkout`).

## Commands

```bash
bun exact.mjs --help
bun exact.mjs contract build "$PWD/app.contract" --json --errors-only
bun .exact/checkout/scripts/no-tells.mjs .
# from Wawona repo root:
cargo xtask ui macos
cargo xtask agent grade macos --rebuild
```

Required Exact reading: `.exact/checkout/docs/start-here.md` and
`.exact/checkout/AGENTS.md` (LLP 1115 / no-tells). Wawona skills:
`wawona-exact-contract`, `wawona-exact-forced`.
