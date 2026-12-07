---
name: repo-wawona-io-priors
description: Index of repo.wawona.io Cursor skills and rules. Use at every task start in this repo, and whenever the work mentions Sileo iOS debs, /search/, Packages, jailbreak landing, Mode B tipa/deb, or retired wasm/Termux paths. Pointers only.
---

# Priors index (this repo)

Read the named skill or rule. Do not copy the body here. After adding a skill
or rule, add one row. Capture flow: `repo-wawona-io-learn`.

Tracked copies: `.cursor/skills/` and `docs/agent-skills/`. Rule:
`repo-wawona-io-agent-learn`.

## Skills

| Skill | When |
|-------|------|
| `repo-wawona-io-priors` | Task start. Pick the row. |
| `repo-wawona-io-catalogs` | Search UI, Packages, landings, Sileo Mode B, firewall |
| `repo-wawona-io-learn` | Durable finding this session |

Org skills still apply: `wawona-rag`, `wawona-write`, `wawona-learn`,
`wawona-caveman`. Product map: `wawona-product-map`,
`wawona-ios-mode-b-channels`.

## Rules (hard gates)

| Rule | When |
|------|------|
| `repo-wawona-io-agent-learn` | Always. Read skills. Write new learnings back. |
| `repo-wawona-io-channels` | Sileo / jailbreak only. No wasm host. No Termux. |
| `repo-wawona-io-maintainers` | GitHub-queryable maintainers on every package |
| `repo-wawona-io-ports` | Port names = upstream; versions = upstream; homepage + source |
| `wawona-product-map` | Mode B Sileo vs store. Do not conflate. |
| `wawona-no-em-dash` | Copy |

## Hard-won (do not re-learn)

- Do not rank iOS APT clients in `/search/` copy (no "Sileo, then Irisin…"). They are interchangeable package managers.
- This host no longer publishes wasm or Termux. Leave legacy `wasm/v1` trees unadvertised until a deliberate delete.
- Ports use the upstream software version and `homepage` (nixpkgs-style). Never brand names with `wawona-` / `wwn-` unless the product is Wawona itself (Mode B app / tweaks).
