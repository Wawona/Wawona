# Wawona ship channels

Multi-platform ship (native per OS). Not one cross-compiled binary for all hosts.

## Channels

| Channel | Artifact | Automation | Who |
|---|---|---|---|
| **GitHub Release** | `Wawona-{calver}-{platform}-{arch}.{ext}` | `Ship: GitHub assets` on tag `v*` | Everyone; mirrors on [wawona.io/download/](https://wawona.io/download/) |
| **App Store Connect / TestFlight** | store IPA (+ build number) | `Ship: beta` after green Gate: products on `master` | Apple store family; Exact store min OS |
| **Play Store** | AAB / APK | `Ship: beta` | Android Mode A |
| **Web** | Exact web host | GitHub Release / pages | planned |
| **repo.wawona.io** | `.tipa` + rootless/rootful `.deb` | package tipa/deb lanes | Jailbreak iOS **13.0 through latest (27)** |

## Floors (do not conflate)

| Path | Min OS | Max |
|---|---|---|
| App Store / TestFlight Exact IPA | store Exact floor (17.0 today) | latest |
| Jailbreak tipa / Sileo deb | **13.0** | **27** (and later when shipped) |

ASC does not support iOS 13/14 today. Those users get Wawona only via
`https://repo.wawona.io/`. Never put Mode B / JIT / jailbreak strings into
ASC or Play artifacts.

## Operator loop

```bash
cargo xtask gate all          # compile + proof on this host
cargo xtask ship preflight
cargo xtask ship downloads-manifest
# tag vYY.M.D when Gate green → GitHub assets
# promote master → Ship: beta → ASC + Play
```

Naming: `docs/agent-rules/wawona-release-assets.md`. Host Wayland tip:
`docs/agent-rules/wawona-host-wayland.md`.

## Hard rejects

- Unversioned Release basenames on GitHub/store
- Mode B tipa/deb through Ship: beta / TestFlight
- Claiming ASC covers iOS 13/14
- Skipping wawona.io/download sync after a public Release
