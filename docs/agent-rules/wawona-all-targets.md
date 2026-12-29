# Platform scope (`ALL_TARGETS`)

Authority: repo-root [`platforms.json`](../../platforms.json) and [Wawona's North Star](../../NORTH_STAR.md). NORTH_STAR defines the quality and proof standard; ALL_TARGETS defines its full scope.

## Aliases

| Alias | Meaning |
|---|---|
| `ALL_TARGETS` | Every product platform in `platforms.json` `aliases.ALL_TARGETS` |
| `APPLE_TARGETS` | iOS, iPadOS, macOS, visionOS, tvOS, watchOS |
| `MOBILE_TARGETS` | iOS, iPadOS, Android, planned iPhone Duo and Android foldables |
| `FOLDABLE_TARGETS` | iPhone Duo and Android foldables; test native posture/display APIs and continuity |
| `SPATIAL_TARGETS` | visionOS and planned Android XR |
| `DESKTOP_TARGETS` | macOS, Windows, Linux |
| `WEARABLE_TARGETS` | watchOS, Wear OS, AsteroidOS (Asteroid paint: `wawona-asteroid-native-paint`) |
| `VEHICLE_TARGETS` | CarPlay, Android Auto (template hosts; entitlement fail-closed) |
| `DISPLAY_TARGETS` | External display (host-dependent input and output capabilities) |
| `TV_TARGETS` | tvOS |
| `WEB_TARGETS` | Web |
| `EXACT_HOSTS` | Targets with an Exact host path today (includes vehicle / external) |
| `SHARED_CORE` | Exact Contract + Rust domain (not a paint host) |

## When a prompt says `ALL_TARGETS`

1. Read `platforms.json` (do not hardcode the list from memory).
2. Discover applicable implementations (Exact Contract, product Swift/Compose, seams).
3. Apply the change on every applicable target and discover actual device capabilities, not only OS names.
4. Preserve native conventions; leave Exact chrome look unsaid (`wawona-exact-contract`).
5. Prefer shared Contract / Rust domain over per-toolkit forks.
6. Build, test, and validate each target independently when claimed verified.
7. Report a completion matrix per target/device profile, with native/adapted/unavailable protocol mapping and actual proof status separate. Run `cargo xtask verify north-star` before publishing a claim.
8. Never silently omit a target. Mark `planned` / `blocked` / `forbidden` / `n/a` with reason.

`ALL_TARGETS` is **not** "whatever boots on this Mac."

This also applies to OS releases within a target. Follow
[Apple OS longevity and native UI fidelity](wawona-apple-os-longevity.md):
report per-version/per-mode evidence and keep old stock UI idioms.

## Exact UI

Wawona Exact chrome lives in `exact/apps/wawona/app.contract` (sibling Exact
checkout). One file paints every Exact host. Skills: `wawona-exact-contract`,
Exact `llp-orient`, shelf recipe. Gate: `bun scripts/no-tells.mjs apps/wawona`.

## Related

- `wawona-platform-targets` (capability four-state gates)
- `wawona-exact-contract` (Contract UI skill)
- Issue #67 close path: Exact UI + Rust UniFFI (`exact/apps/wawona/docs/issue-67-exact-path.md`)
