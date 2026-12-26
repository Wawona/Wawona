# EXACT3-MIGRATION-026: Exact 2 to Exact 3 Migration Audit

Reference guide: https://exact.expo.dev/docs/migrate
Archived Exact 2 checkout: `/Users/8amps/Wawona/exact` (read-only; app moved to `/Users/8amps/Wawona/Wawona/apps/wawona` per `exact/apps/wawona/MOVED.md`).
Exact 3 framework pin: `75bdb420d9406ffa33b0328dfd855e8c7a7094ab` (`Wawona/exact` PR #2).

## 1. Upstream `exact migrate --from-exact2` Findings Matrix

| Area / Finding | Status | Evidence |
|---|---|---|
| `app.contract` syntax (`exact2` vs `exact3`) | `migrated` | Archived Exact 2 reports `ready for exact migrate --write`; Exact 3 reports `unchanged`. |
| `app.json#/modules/0` object -> `packages: ["local/wawona-present"]` | `migrated` | Exact 2 used `{"tag": "wayland-present", ...}`; Exact 3 uses string package ID `"local/wawona-present"`. |
| `data-layer`: `answer` -> named exports in `app.ts` | `migrated` | `apps/wawona-exact3/app.ts` uses pure named exports over `catalogState` (no top-level mutable state). |
| `modules/wawona-present/module.contract:1:1` (`found module`) | `inapplicable` | `exact migrate` parses `module.contract` with the app parser; false positive on valid Exact 3 module syntax. |
| `storage.fs` (`app:/data/machines.json` v1 -> `catalogState` v3) | `migrated` | Replaced with versioned Rust converter `apps/wawona-exact3/migration/v2_to_v3.rs` (`5/5` tests pass, UTF-8 round-trip verified). |
| `storage.sqlite` | `inapplicable` | Wawona Exact 2 app has zero `storage.sqlite` usage. |
| `secret.keep` | `inapplicable` | Wawona Exact 2 app has zero `secret.keep` credential keys; app identity preserved (`com.aspauldingcode.wawona.exact`). |
| `collection` / `streams` / `ota` | `inapplicable` | Not used by Wawona Exact 2 app. |
| `persist` (root settings) | `migrated` | Declared via `state ... persist` on macOS/iOS/Android/Web. |
| `host.macos.link` workstation paths | `migrated` | Removed all 8 hardcoded `/Users/8amps/Wawona/Wawona/...` entries (including retired `libghostty-vt-0.1.0-dev+521cf2c-nix`). |

## 2. Rust Migration Converter (`apps/wawona-exact3/migration/v2_to_v3.rs`)
- Command: `rustc --test apps/wawona-exact3/migration/v2_to_v3.rs -o /tmp/v2_to_v3_test && /tmp/v2_to_v3_test`
- Result: **`5 passed; 0 failed`** (`0.00s`):
  - `migrates_exact2_fixture_preserving_profiles_tags_and_links`
  - `migration_is_idempotent` (caught and fixed raw UTF-8 byte round-trip bug on `·` U+00B7)
  - `rejects_corrupt_json_without_overwriting_target` (atomic temp + rename; sentinel preserved)
  - `handles_missing_source_explicitly`
  - `rejects_unsupported_schema_version`
- Zero real user records touched during testing. Coordinate with `#269` for durable runtime profile transactions.

## 3. Clean `app.json` Audit
Removed 8 machine-specific `-L/Users/8amps/Wawona/Wawona/...` entries from `host.macos.link` (including retired `libghostty-vt-0.1.0-dev+521cf2c-nix`). Post-edit checks:
- `/Users/`: `CLEAN`
- `libghostty`: `CLEAN`
- `/nix/store`: `CLEAN`
- `.deps/macosx/store`: `CLEAN`
- Portable flags retained: `-lwawona`, `-u _WWNCore*` / `_WWNBridgePopPendingBuffer`, `-framework Metal/QuartzCore/IOSurface`, `-lxkbcommon`.

## 4. Host Checks (After `app.json` Cleanup)
- `macos`: `rc=0 errors=0 warnings=0`
- `web`: `rc=0 errors=0 warnings=0`
- `android`: `rc=0 errors=0 warnings=0`
- `ios`: `rc=0 errors=0 warnings=0`

## 5. iOS / iPadOS Module Linking Status (North Star Lab)
- `compile` (Contract check): `PASS` (`rc=0 errors=0 warnings=0`).
- `ui viewport`: `WawonaPresentIosInstance` (`modules/wawona-present/ios/WawonaPresent.swift`) is a clean UIKit/Dynamic Type viewport stub showing session metadata.
- `link` / `real Wayland pixels` / `input`: **`BLOCKED`** — static `libwawona.a` iOS slice is not yet linked into the Exact 3 iOS simulator pack. No fake Wayland frame claims.
