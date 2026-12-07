---
name: repo-wawona-io-catalogs
description: Sileo-only host for repo.wawona.io. Use when editing /search/, Packages, jailbreak landings, OpenSearch, Mode B debs/tipa, or wawona.io package CTAs. No wasm host. No Termux.
---

# Sileo catalog only

One host. One audience: jailbroken iOS. Hard gate:
`.cursor/rules/repo-wawona-io-channels.mdc`.

| Catalog | Humans | Machines | Who |
|---------|--------|----------|-----|
| Sileo debs | `/search/` | APT at `https://repo.wawona.io/` (`Packages`) | Jailbroken iOS / iPadOS |

Architectures: `iphoneos-arm64` rootless, `iphoneos-arm` rootful, optional
`iphoneos-arm64e` RootHide. Never `aarch64` Termux rows.

Do not rank iOS package managers in UI copy.

HTML landings:

- `/jailbreak/`, `/deb/` → `/search/`
- `/termux/`, `/wasm/` → retired redirects to `/search/`

## Publish set

- Wawona Mode B for Sileo (`.deb`) and TrollStore (`.tipa`)
- Wawona tweaks (ElleKit and related)
- Native Wayland software that runs with Wawona on jailbreak iOS

## Never

- Advertise or host wasm / `wpm` on this domain
- Termux / Android sideload APT instructions
- Mixed wasm+deb search UI
- App Store / Play install paths from this APT tree

Canonical RAG target: `wwn-mcp/knowledge/wawona/repo-wawona-io-catalogs.md`.
