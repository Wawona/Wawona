# Wawona CI. What runs, where, and why

> **Public subset** (no secret procedures). Secrets stay in
> [`maintainers/secrets.md`](./maintainers/secrets.md).

Branch policy lives in [`.cursor/rules/wawona-branch-workflow.mdc`](../.cursor/rules/wawona-branch-workflow.mdc).
Green-light gate *layers* (L0-L4) live in [`2026-greenlight-gates.md`](./2026-greenlight-gates.md).
Binary cache: [`flakehub-cache.md`](./flakehub-cache.md).
Flake registry (rolling public releases): [`flakehub-registry.md`](./flakehub-registry.md).
Build dedupe: [`2026-build-ci-optimization.md`](./2026-build-ci-optimization.md).
Release secrets (tier 0): [`maintainers/secrets.md`](./maintainers/secrets.md).

## Versioning (CalVer)

Marketing version is **`YY.M.D`** (year Â· month Â· day), Apple-style year major
(`26` = 2026). Source of truth: [`VERSION`](../VERSION). Git tags are
`vYY.M.D` (e.g. `v26.8.6`). Same-day re-ships keep the marketing version and
bump **build number** (`WAWONA_BUILD_NUMBER` / `CURRENT_PROJECT_VERSION`) only.
Do not use semver majors for product releases.

Product CI checks CalVer against the current `America/Los_Angeles` date.
When a run crosses midnight there, an older branch version fails closed in
the Xcode prebuild phase before the product can be archived or uploaded. Bump
`VERSION`, `Cargo.toml`, and the Wawona package entry in `Cargo.lock` together,
then rerun the product gate. Do not bypass this check for a fresh release tip.

## Day-to-day efficiency (P4)

- **Local before Gate: products.** Prove link/UI locally (`cargo xtask build|tip`,
  Exact `build.mjs`). Do not burn the queue on discoverable failures
  (`wawona-local-before-ci`).
- **Tip app for tests.** Appium / agent-device / sim smoke use
  `cargo xtask tip <platform>` stamps. Never `/Applications/Wawona.app`
  (`wawona-test-tip-app`).
- **Appium on GH Mode A UI.** Not agent-device on runners (`wawona-appium-ui-gh`).
- **Never cancel tip gates.** Soft supersede handles obsolete SHAs
  (`wawona-ci-no-cancel`).
- **ASC/Play.** Fastlane `app-store-connect` export + SwiftSupport asserts;
  CalVer today. Mode B never via Ship: beta.
- **Compile path.** `cargo xtask deps get` + `cargo xtask build|tip` + Exact
  `build.mjs`. Nix stays L0/L1 slices + Linux CI (#68 track), not a second
  Apple/Android app generator.

## How to read CI (10 seconds)

1. Open the run.
2. Click the job named **RESULT: PASS or FAIL?** or **Verification report**.
3. Read the **Summary** tab table.

| You see | Means |
|---|---|
| **PASS** | Good |
| **FAIL** | Broken. Fix that row. Do not promote |
| **SKIP** | Newer commit exists. Ignore this run |

Job names are plain English (`Build: iOS`, `Test: Android opens`). Each Gate: products call only lists jobs that actually run (no skip spam from other platforms).

Before `development` â `master`, you need three greens on the **same tip**:

1. Workflow **Verification** (job **Verification report**)
2. Workflow **Gate: packages**
3. Workflow **Gate: products** (job **RESULT: PASS or FAIL?**)

## Automation decision table

Which tool owns each lane. Graph source: `.agent-device/graph/g2-build.toml`
(build edges), `g6-impact.toml` (local proof per path), `g7-conflicts.toml`
(open and blocked items).

| Lane | Owner | Needs Nix | Needs Xcode toolchain | Agent may run |
|---|---|---|---|---|
| Dependency slices | `cargo xtask deps get <sdk>` | Only when the slice is not fetchable (today every `deps.lock` slice is `sha256-local-*`, so a clean checkout needs `WAWONA_DEPS_MIRROR` or Nix) | No | Yes |
| Rust backend | `cargo xtask backend <slice>` | No | Apple slices (SDK sysroot) | Yes |
| Apple app (macOS, iOS family, CarPlay) | Exact `host/apple/build.mjs` via `cargo xtask build\|tip` | No | Yes (`swiftc`, `actool`, `codesign`; no `.xcodeproj`) | Yes |
| Android, Wear OS, Android Auto | `cargo xtask build android\|wearos` | No | No | Yes |
| Linux product bundle | `nix build .#wawona-linux` | Yes | No | Yes, on Linux |
| Exact Contract chrome grade | `cargo xtask agent grade <platform>` | No | Apple hosts | Yes |
| Mode A product UI on GH runners | Appium (`ui-appium.yml`) | No | Apple lanes | Read only (no cancel) |
| Local product UI and vphone Mode B | agent-device | No | Apple lanes | Yes |
| Host-Wayland proof | `cargo xtask proof mac-rootless`, `bench mac-present` | No | Yes | Yes |
| Store upload | Fastlane via **Ship: beta** on `master` | No | Yes | **No** (signing, credentials) |
| GitHub Release assets | **Ship: GitHub assets** on tag `v*` | No | Yes | **No** (tags) |
| Promote `development` to `master` | Fast-forward after three greens on one tip | No | No | **No** without explicit approval |

Promotion chain: `development` push, then Verification report, Gate: packages
and Gate: products green on the same SHA, then fast-forward `master`, then
Ship: beta (stores) through `workflow_run`, then optional tag `v*` for
Ship: GitHub assets.

Blocked items stay in G7 with a proving command. Example: publishing the
`deps.lock` slices to GHCR removes the Nix fallback for a clean checkout, but
it needs registry credentials.

## When to beta vs release

| You doâ¦ | Runsâ¦ | Shipsâ¦ |
|---------|-------|--------|
| Work / PR on **`development`** | **Verification** + **Gate: packages** + **Gate: products** (full product matrix + GUI smoke) | Nothing to stores or GitHub Releases |
| Promote green tip â **`master`** (push) | **Gate: products** (full matrix); then **Ship: beta (stores)** + **Ship: beta AppImages** via `workflow_run` | TestFlight + Play **internal** (CI smoke via `fastlane android beta`). Open testing is `fastlane android beta_open` (Play `beta` track) after production access. Closed Alpha interim is `fastlane android beta_closed` (Play `alpha`). Linux AppImage artifacts reused from Gate: products |
| Tag **`v*`** on a release commit | **Ship: GitHub assets**; store beta via **Ship: beta** `workflow_dispatch` if needed | GitHub Release assets (+ optional store dispatch) |

**Play Draft-app note (2026-10-12):** Closed Alpha accepted a **draft** promote of internal `1791787807` (`PLAY_PROMOTE_INTERNAL=1 PLAY_RELEASE_STATUS=draft`). Open testing still needs Dashboard store listing + production access. Countries / tester emails for Alpha are Console UI after the draft lands.

**Play internal version codes:** `github.run_number` is scoped to one workflow
and can be lower than a release already on Play. Android beta builds therefore
use the UTC Unix timestamp as `versionCode` (below Android's `2100000000`
limit). Keep the code monotonic across all Play tracks and release mechanisms.

**Apple Watch iCloud signing:** The iPhone and Watch App IDs both need the
iCloud capability because the Watch target carries the CloudKit entitlement.
`fastlane regenerate_signing` enables both before it force-regenerates the
App Store profiles. CI installs those profiles read-only, so rerun signing
bootstrap and sync the `release-beta` secrets after a profile change.

**Promote rule (repo law):** `development` â `master` only when the tip is green on **Verification report**, **Gate: packages**, and **Gate: products**. Gate: products is green only when **every** product cell succeeds: iOS, iPadOS, tvOS, watchOS, visionOS, macOS, Android, Linux AppImages (plus wired GUI smoke). Do not promote on a partial matrix.

The Watch product cell builds both the simulator app and the Watch device app. The device build runs the `Build Rust Backend via Nix` phase for the same Watch target embedded by the iOS archive. Simulator-only builds omit that device target, so they cannot qualify the ASC upload gate.

The shared uutils workspace expansion changes the generated `uucore` manifest. Keep its dependency edges in the canonical `Cargo.lock` synchronized with the injected manifest because Linux UI and AppImage builds vendor from that lockfile. A mismatch fails `cargoSetupPostPatchHook` before compilation.

Android's executable multicall must build from `wwn-uutils-rs.lib.coreutilsSrc` (the pristine upstream CLI source). `mkPatchedSrc` converts the umbrella into Apple's in-process static library. Feeding that source to the Android binary recipe fails compilation in `src/bin/coreutils.rs` before the APK can be staged.

OSV exceptions belong in the root `osv-scanner.toml`, with a specific affected path, a dated expiry, and a removal or reevaluation trigger. Do not suppress a finding solely to make CI green. The current temporary exceptions cover optional lockfile-only `basic-toml` and two `cgmath` advisories inherited from pinned Smithay 0.7. Recheck before expiry and remove each exception when its dependency path changes.

**Soft supersede:** WIP workflows use `cancel-in-progress: false` and `cargo xtask ci tip`. Obsolete SHAs exit success as `superseded` (not Cancelled). The live tip runs the full gates. Agents must never `gh run cancel` to clear the queue.

Workflow display names use a role prefix (`Gate` / `Build` / `Watch` / `Ship`). Filenames stay as before (`nix.yml`, `device-gate.yml`, â¦).

## Long-lived branches

Only **`development`** (WIP) and **`master`** (green / prod). Delete feature branches after merge. Do not keep parallel long-lived tips (`rust-xtask`, `xcode27-project`, cursor/*).

## Branch x workflow

| Workflow | `development` | `master` | Why |
|----------|:-------------:|:--------:|-----|
| **Gate: packages** (`nix.yml`) | push + PR | push + PR | L0-L2: verify, cargo/swift tests, curated backends; **native path filter** skips Darwin matrix on docs-only tips; Android Gradle/meson path-filtered |
| **Gate: Wayland conformance** (`wayland-conformance.yml`) | relevant push + PR, nightly | relevant push + PR | Full nixpkgs WLCS battery on x86_64/aarch64 Linux; strict verdict plus XML/JSON/Markdown reports ([details](./testing/wlcs-conformance.md)) |
| **Gate: wasm-wayland** (`wasm-wayland.yml`) | path filter push/PR | path filter push/PR | Wawona Runtime wiring + Weston headless SHM smoke against locked `wwn-wasm` (not a promote blocker) |
| **Verification** (`verify-all.yml`) | push + PR | push + PR | Helpers / formal / vectors. Required ruleset check **Verification report**. Soft supersede on non-tip |
| **Gate: products** (`device-gate.yml`) | path filter push | path filter push | Full matrix: iOS + **apple-family** (iPadOS/tvOS/watchOS/visionOS) + macOS + Android + AppImages + GUI smoke. Soft supersede on non-tip |
| **Build: products** (`product-build.yml`) | via Gate: products / Ship | via gate / Ship: GitHub assets | One matrix over [`.github/ci-product-matrix.json`](../.github/ci-product-matrix.json). Apple/Android: `cargo xtask`; AppImage: `nix build .#wawona-appimage`. Ship workflows rename and upload. |
| **Build: GUI smoke** (`device-e2e-*.yml`) | via Gate: products (`products_ready`) | via gate | Runtime smokes use **platform tools** on runners: iOS `simctl`, Android `adb`/`uiautomator`, macOS compositor-host script. **No agent-device CLI in Gate.** Agent-device stays for local/lab/vphone. |
| **Watch: graphics nightly** (`nightly-full-matrix.yml`) | schedule / dispatch | - | Graphics + protocol drift + Weston/XWayland capability (does **not** re-run Gate: products) |
| **Watch: TestFlight feedback** (`testflight-feedback.yml`) | schedule / dispatch | schedule / dispatch | Poll ASC TestFlight screenshot/crash feedback â GitHub issues (PII stripped). `release-beta` secrets. Not a promote gate |
| **Watch: idle memory** (`leak-idle-gate.yml`) | schedule + dispatch | schedule + dispatch | Launchâ60s footprint/PSS plateau on product iOS/Android/macOS via **platform tools** (`simctl` / `adb`+`uiautomator` / direct macOS exec). **No agent-device CLI on runners.** Fails with `LEAK_GATE_FAIL targets=â¦` ([docs/testing/leak-idle-gate.md](./testing/leak-idle-gate.md)). Independent advisory diagnostic, not part of the blocking product gate |
| **Watch: Appium UI matrix** (`ui-appium.yml`) | nightly + path filter `development` + dispatch | - | Appium matrix (`cargo xtask appium`, gates in `Tests/appium/`): native UI + Wayland keep-set + catalog clients as real Wayland guests (Colima on Darwin, nested on Linux via `cargo xtask appium launch`). `macos-27` Apple jobs; `ubuntu-latest` KVM Android + Xvfb Linux. **No agent-device.** Not a promote blocker until native lane replaces Build: GUI smoke ([details](./testing/appium-ui-matrix.md)) |
| **FlakeHub publish** (`flakehub-publish.yml`) | tags `vYY.M.D` + dispatch | - | Registry only ([`flakehub-registry.md`](./flakehub-registry.md)). **Not** every development push. Binary cache is separate ([`flakehub-cache.md`](./flakehub-cache.md)) |
| **Ship: beta (stores)** (`release-beta.yml`) | - | after green master **Gate: products** (`workflow_run`) + dispatch | Fastlane TestFlight / Play. **Never** uploads without a green full Gate: products for that SHA (dispatch is the operator escape) |
| **Ship: beta AppImages** (`ship-beta-appimage.yml`) | - | after a green master **Gate: products** (`workflow_run`) | Re-publishes that run's same-SHA `product-appimage-*` as 30-day `wawona-beta-appimage-*` via cross-run `download-artifact`. **no rebuild, no fallback** |
| **Ship: GitHub assets** (`release.yml`) | - | tags `v*` (+ `workflow_dispatch`) | GitHub Release: DMG/APK/AppImage from product-build (`macos-app` / `android-apk` / `appimage` only; tip_key `ship-assets-<tag>`); IPA via Fastlane `ios github_ipa` (match+gym, same as Ship: beta). macOS DMG is **Developer ID signed + notarized** |

### Binary filenames (three channels)

Same token order everywhere: **app â calver â platform â arch â [build] â ext**.
Public developer doc: [wawona.io/docs/prebuilt-naming/](https://wawona.io/docs/prebuilt-naming/). Agent rule: [`docs/agent-rules/wawona-release-assets.md`](./agent-rules/wawona-release-assets.md).

| Channel | Pattern | Example |
|---------|---------|---------|
| **GitHub Release** (`v*` tag) | `Wawona-{calver}-{platform}-{arch}.{ext}` | `Wawona-26.8.12-macOS-arm64.dmg`, `â¦-iOS-arm64.ipa`, `â¦-Android-arm64.apk`, `â¦-Linux-x86_64.AppImage`, `â¦-Linux-arm64.AppImage` |
| **Store upload** (TestFlight / Play internal) | `Wawona-{calver}-{platform}-{arch}-{build}.{ext}` | `Wawona-26.8.12-iOS-arm64-142.ipa`, `â¦-tvOS-â¦`, `â¦-visionOS-â¦`, `â¦-Android-arm64-142.aab` |
| **product-build / Gate** | Short unversioned until a ship boundary | `Wawona.apk`, `Wawona.app`, `Wawona-x86_64.AppImage` / `Wawona-aarch64.AppImage` |

- **No unversioned GitHub aliases** (`Wawona.apk`, `Wawona-macOS-arm64.dmg`, bare `Wawona-x86_64.AppImage` on the Release). Rename at the ship boundary.
- Linux filename maps `aarch64` â `arm64`. Store Apple IPAs use platform tokens `iOS` \| `tvOS` \| `visionOS` (not scheme-first `Wawona-iOS-â¦`).
- Historical release assets keep old names until the next `v*` / next beta upload.

**macOS DMG layout (drag-install):** the GitHub Release DMG holds `Wawona.app`, an `Applications` symlink and `README.txt`, and no `WawonaAgent.pkg`. Launch Agents and the login item are in Wawona Settings, Permissions.

**macOS notarization (Gatekeeper):** `release-macos` uses Environment `release-beta` secrets (`DEVELOPER_ID_APPLICATION_P12_BASE64`, `MATCH_PASSWORD`, `APP_STORE_CONNECT_*`) and `cargo xtask package dmg --notarize`: inside-out `codesign` with the hardened runtime and [`Wawona-macOS-DeveloperID.entitlements`](../src/resources/app-bundle/Wawona-macOS-DeveloperID.entitlements), an `hdiutil` UDZO DMG, `notarytool submit --wait` and `stapler staple`. Without this, a downloaded app shows “damaged and can’t be opened” (quarantine and an ad hoc signature). Re-ship an existing tag from Actions, **Ship: GitHub assets**, `workflow_dispatch` (`tag=vYY.M.D`, optional `build_ref`).

**watchOS store shipping:** bare `Wawona-watchOS` archives cannot export `app-store-connect` (seen on Xcode 26). The companion is **embedded into `Wawona-iOS`** under classic `Watch/` (the project's Embed Watch Content phase; App Store Connect expects this layout). Never add standalone watch to `APPLE_BETA_TARGETS`. Gate: products builds the device Watch app and its Rust backend before the simulator product to catch the archive build phase before ASC upload. See [the WatchOS device build preflight](testing/watchos-device-preflight.md) and [#136](https://github.com/Wawona/Wawona/issues/136).

**Apple beta archive and ASC processing gate:** simulator product builds do not prove that the signed device archive compiles its embedded Watch app. The `ios beta` lane must archive, export, and validate every selected Apple beta IPA before it uploads the first one. Keep the exact prepared IPAs and upload those same files. This makes a Watch Swift compile error, signing/export failure, or local IPA invariant fail the store workflow before any TestFlight submission. A Watch ABI declaration must have one Swift declaration per native symbol in the target module; calling a second `@_silgen_name` declaration that collides with a static ABI wrapper can fail the device archive. The arm64_32 Watch compatibility slice intentionally omits Nix Rust, PTY, and terminal libraries, so its Swift-referenced C symbols need weak fail-closed Watch stubs. The arm64 slice must continue linking the real libraries. Reproduce with `CI=true WAWONA_DEBUG_SCHEME=Wawona-iOS fastlane ios debug_export`, which archives and exports without uploading. After transport, Fastlane polls Apple's `buildUploads` API using the exact version, build number, and platform and requires a new record to reach `COMPLETE`; `FAILED`, missing records, and timeout fail the lane. Unit tests for baseline matching, pending processing, rejection, and missing records run in both the release workflow and the native fast-path gate. Transport success and `altool --validate-app` are not ASC acceptance.

Changes under `fastlane/**` or to `.github/workflows/release-beta.yml` also trigger Gate: products on `development` and `master`. This keeps release-pipeline-only changes connected to the green-master workflow that starts the store upload and checks Apple's final verdict.

**IPA export (ITMS-90426):** gym archives only; Fastlane runs `xcodebuild -exportArchive` with an explicit `ExportOptions.plist` (`method: app-store-connect`) because gym 2.232 rewrites custom plists back to deprecated `app-store`.

**Embedded Swift dylib signing, when actually needed (ITMS-90429/90427/90433):** any `Frameworks/lib*.dylib` we embed must be **re-signed with the app's own distribution identity** (`embed_swift_runtime_into_archive!` runs `codesign --preserve-metadata=identifier,entitlements,flags` after copying from the toolchain, with a normal secure timestamp. Not `--timestamp=none`, which left these as the only untimestamped signatures in an otherwise fully-timestamped archive). A straight copy keeps Apple's own toolchain signature and ASC rejects with `ITMS-90433` ("doesn't have the correct code signature"). `SwiftSupport/<platform>/` is the opposite: it must stay **Apple-signed**, so its bytes come fresh from the toolchain via `xcode_swift_lib_source`, never from the (now re-signed) `Frameworks/` copies.

**The actual root cause (settled by the builds 60-120 `buildUploads` record): loose non-Swift dylibs in `Frameworks/`, not SwiftSupport content.** Every iOS upload from build 60 (July, **pre-watch**) through 120 failed with rotating `ITMS-90426`/`90429`/`90433`, while the tvOS/visionOS ipas of the same commits were always `COMPLETE`. Including build 119 (textbook ABI-stable iOS+Watch, no SwiftSupport â 90426) and build 120 (full legacy layout: `SwiftSupport/{iphoneos,watchos}` with set-parity and byte-identical Apple-signed copies, verified in the uploaded artifact â still 90429 listing dylibs that were physically present). The one constant, present **only** in the iOS ipa: ANGLE's loose `Payload/Wawona.app/Frameworks/libEGL.dylib` + `libGLESv2.dylib` (the flat `iland dlopen` convenience copies; tvOS never bundles ANGLE, visionOS's embed glob never matched). **App Store bundles must not contain loose (non-framework-wrapped) `.dylib` files under `Frameworks/` (TN2435)**. The only loose dylibs ASC sanctions there are pre-ABI Swift runtime dylibs (`libswift*`), so any other loose dylib flips its Swift Support validator into legacy expectations and produces these errors regardless of SwiftSupport content (same class as tdlib/Flutter's loose `libtdjson.dylib` â 90429 listing `libswift*` names). Fixes: `xcodegen.nix` makes the flat ANGLE copies **simulator-only** (device ships `libEGL.framework`/`libGLESv2.framework` only) and `iLand`'s EGL shim probes the framework-wrapped binaries first (flake input bumped to `d6cf97a`). The canonical accepted shape for every Apple-mobile ipa, watch or not, is ABI-stable: no `SwiftSupport/`, no `Frameworks/libswift*`. Only a genuine `SWIFT_BACKDEPLOY_LIB_NAMES` shim below its native-OS floor may ever be embedded (none at our targets). `WAWONA_WATCH_LEGACY_SWIFT_SUPPORT=1` remains as an escape hatch that ships and deeply validates the full legacy layout for watch-bearing ipas (`embed_swift_runtime_into_archive!` populates bundle `Frameworks/` + archive-root `SwiftSupport/` pre-export; exportArchive verifiably propagates it into the ipa). Leave OFF unless a canonical-shape upload is rejected again. Pre-upload, `assert_ipa_has_swift_support!` hard-gates the final ipa's actual zip contents: `assert_no_loose_dylibs!` (TN2435, the real regression guard), then canonical-shape or (hatch on) `assert_legacy_swift_support!` checks. No ipa reaches ASC without passing. After any real upload, poll the ASC `buildUploads` API for the `COMPLETE`/`FAILED` verdict instead of waiting on the rejection email (`altool --validate-app` passes on binaries ASC later rejects. Never trust it alone).

**Historical (builds 89-104): bundling the full overlay set everywhere was also wrong.** `embed_swift_runtime_into_archive!` used to treat *every* `/usr/lib/swift/lib*.dylib` reference in `otool -L` as needing embedding on **all** targets and dumped the whole toolchain `swift-5.0/<platform>` dir into `SwiftSupport/` as a fallback. Which manufactured content on the watchless tvOS/visionOS IPAs that must not have it, and combined it with signature/zip defects (`--timestamp=none`, append-zip) that kept the watch-bearing uploads failing too (90433 build 89, 90429 build 95, 90426 builds 93/104). The narrow back-deployment whitelist (`SWIFT_BACKDEPLOY_LIB_NAMES` + `swift_backdeploy_needed?`) remains the rule for watchless bundles; the error in 26.8.8's first iteration was extending "embed nothing" to watch-bearing IPAs (builds 110/119 â ITMS-90426). Validate with `fastlane ios debug_export` (`WAWONA_DEBUG_SCHEME=Wawona-iOS`/`Wawona-tvOS`/`Wawona-visionOS`) or the `Ship: beta (stores)` `workflow_dispatch` (`lane: ios debug_export`, `debug_scheme: <scheme>`). The dispatch uploads the built ipa as a `wawona-debug-export-ipa-<scheme>` workflow artifact for direct inspection; after a real upload, check the ASC `buildUploads` API for the synchronous `COMPLETE`/`FAILED` verdict instead of waiting on the rejection email (`xcrun altool --validate-app` passes on binaries ASC later rejects. Never trust it alone).

**tvOS/visionOS export "current platform" mismatch (#138):** exporting `Wawona-tvOS`'s (and `Wawona-visionOS`'s) `.xcarchive` failed with `xcodebuild`: `Provisioning profile "match AppStore com.aspauldingcode.Wawona tvos" has platform "tvOS", which does not match the current platform "iOS"`. Initial theory (stale `xcodebuild`/gym ENV leaking across sequential exports in one Ruby process, the class of bug fastlane ships `xcbuild-safe.sh` for) was **wrong**: it still reproduced in an isolated, single-scheme `fastlane ios debug_export` run. Root cause, found by inspecting a local archive's `Products/Applications/Wawona.app/Info.plist` directly: `src/resources/app-bundle/Info.plist` is shared verbatim (`GENERATE_INFOPLIST_FILE=NO`) across every Apple app target and hardcodes `CFBundleSupportedPlatforms=[iPhoneOS]` + `LSRequiresIPhoneOS=true`. `xcodebuild -exportArchive` reads `CFBundleSupportedPlatforms`. Not `DTPlatformName`/`DTSDKName`, both of which were correctly `appletvos`/`xros`. To decide the archive's "current platform", so a tvOS/visionOS archive whose Info.plist still says `iPhoneOS` gets its own (correctly platform-scoped) provisioning profile rejected. Fixed by deleting those keys after the build (today `cargo xtask xcode embed`; then `xcodegen.nix` `stripIOSOnlyInfoPlistKeysPhase`, a postBuild script deleting those iOS-only keys on the tvOS/macOS/visionOS app targets. The same pattern already used for `Wawona-watchOS`'s "Strip iOS-only keys from Watch Info.plist"). Verified locally end-to-end (archive â embed Swift runtime â export â SwiftSupport inject) for both `Wawona-tvOS` and `Wawona-visionOS` via `fastlane ios debug_export` (`WAWONA_DEBUG_SCHEME=<scheme>`, archive+export only, no upload). The minimal-env `Open3.capture3` export change is kept as a reasonable defensive practice but was not this bug's actual cause.

**`debug_export` must call `setup_ci` (do not skip it):** the first `debug_export` CI run hung for 2h+ at `Signing WawonaUIContracts.framework` with two orphaned `codesign` processes never reaped until the job was cancelled. Not a slow cold build. Root cause: the lane omitted `setup_ci if ENV["CI"]` (present in `beta`/`release`), so there was no dedicated non-interactive keychain with a `codesign:` partition list; `codesign` blocked on a private-key ACL prompt that a headless runner can never answer. Every lane that signs on CI must call `setup_ci if ENV["CI"]` before any `build_app`/`gym_ipa`. `apple-beta`/`android-beta` now also carry `timeout-minutes: 90` in `release-beta.yml` so a repeat of this class of hang fails in under 2 hours instead of consuming the full 6h GitHub Actions default and blocking the `release-beta-<ref>` concurrency group.

Removed: **publish-ios** (use Ship: beta `workflow_dispatch`) and standalone **Android parity** (Gradle/meson folded into Gate: packages).

### Soft supersede (no Cancelled spam)

Gate: products / packages / Verification / Build: products share tip concurrency groups with **`cancel-in-progress: false`**. A tip gate job runs `cargo xtask ci tip`:

- **Tip SHA:** full matrix runs to real green or red.
- **Obsolete SHA:** jobs skip; rollup exits success as `superseded` (not Cancelled).
- **Ship / release** may still cancel-on-newer (rare tag races only).

Promote only cares about a **success** tip Gate: products (full matrix), Gate: packages, and Verification report. Never `gh run cancel` to âmake roomâ for Verification.

### Professional runner contract

1. Least privilege (`contents: read`; `id-token: write` only for FlakeHub Cache / publish).
2. `timeout-minutes` on every job.
3. Nix builds use [`.github/actions/setup-nix-flakehub`](../.github/actions/setup-nix-flakehub/action.yml) (Determinate + FlakeHub Cache).
4. One producer: `product-build.yml` matrix over [`.github/ci-product-matrix.json`](../.github/ci-product-matrix.json). Ship workflows only rename and upload.
5. Path filters skip Darwin on docs-only tips; product-path tips rebuild the **full** product matrix.
6. FlakeHub **Cache** on build jobs; FlakeHub **registry publish** is tags/dispatch only.

### Skipped jobs (what is still OK)

Gate: products calls **one product matrix** (`product-build.yml`). Apple and
Android rows run `cargo xtask`; AppImage rows run `nix build .#wawona-appimage`
(`mkProduct` in `dependencies/wawona/products.nix`). You should **not** see
dozens of per-platform skip spam from deleted thin `product-*.yml` files.

Expected skips that remain:

| Class | Where | Why |
|-------|-------|-----|
| Soft supersede | tip check / RESULT | Newer commit exists. Ignore the run |
| Leak `products_ready` | [`leak-idle-gate.yml`](../.github/workflows/leak-idle-gate.yml) | Gate already built products; leak downloads artifacts instead of rebuilding |
| Android APK inside e2e | [`device-e2e-android.yml`](../.github/workflows/device-e2e-android.yml) | When `products_ready=true`, the in-smoke APK rebuild is skipped |

**UI trap:** soft-fail leak cells (`continue-on-error`) can show **red children**
while `Gate: products` is still **success**. The GitHub job conclusion (green after
`continue-on-error`) is not the real leak verdict. Read `LEAK_GATE_FAIL targets=â¦`
/ `verdict.json`. Gate: products stays green regardless.

**Cancelled** (distinct from Skipped) only comes from tip concurrency: a newer
push cancels the older `device-gate-<tip>` / `product-build-<tip>-*` /
`nix-ci-<ref>` run. Expected. The one **wrong** kind of cancel is sharing a
tip_key across unrelated workflows. Fixed by keeping `bundled-clients-*`,
`leak-idle-*`, `ship-beta-*`, and `ship-assets-*` off Gate's `product-build-<tip>`
group (anti-pattern #7).

**Harness-only commits must be in the path filter.** Because Gate: products
runs the leak/bundled-clients harness via `products_ready`, edits to
`xtask/src/lab/` or the leak and bundled-clients
`.yml` files must be listed in [`device-gate.yml`](../.github/workflows/device-gate.yml)
`on.push.paths`. Otherwise they green **Gate: packages** and leave **Gate: products**
on the previous SHA. Until such a path is added, exercise the fix with
`gh workflow run "Gate: products" --ref development`.

## Single-build product pipeline

Pure ship/test binaries are built **once per SHA** by
[`product-build.yml`](../.github/workflows/product-build.yml) (**Build:
products**) from one matrix:
[`.github/ci-product-matrix.json`](../.github/ci-product-matrix.json).
Apple / Android rows run `cargo xtask build`. Linux AppImage rows run
`nix build .#wawona-appimage` via `mkProduct` in
[`dependencies/wawona/products.nix`](../dependencies/wawona/products.nix).
Ship workflows only rename and upload. Thin per-platform `product-*.yml`
producers are gone.

| Artifact | Build | Consumers |
|----------|------|-----------|
| `product-ios-sim` | `cargo xtask build ios` | Build: GUI smoke, Watch: idle memory |
| `product-*-sim` (iPadOS / tvOS / watchOS / visionOS) | `cargo xtask build <target>` | Gate: products matrix |
| `product-ios-modeb` | `cargo xtask package ios-mode-b` | Mode B tipa / Sileo debs |
| `product-android-apk` | `cargo xtask build android` | Build: GUI smoke, Watch: idle memory, Ship: GitHub assets |
| `product-macos-app` | `cargo xtask build macos` | Build: GUI smoke, Watch: idle memory, Ship: GitHub assets (DMG wrap). Mode A present + Mode B dylib on macOS |
| `product-macos-desktop-host` | same macOS app (Mode B assert) | Developer ID / Desktop Replacement Mode B. Assert dylib present via `cargo xtask artifact mode-b` |
| `product-appimage-<system>` | `nix build .#wawona-appimage` (`mkProduct`) | Ship: beta AppImages (reused cross-run via `workflow_run`, not rebuilt), Ship: GitHub assets |

Helpers: `cargo xtask ci fetch-product`. Filter with
`workflow_dispatch` / `workflow_call` input `only`
(`all` \| `ios-sim` \| `ios-modeb` \| `apple-family` \| `android-apk` \|
`macos-app` \| `appimage`).

Signed IPA/AAB remain **impure** Fastlane/Release steps (secrets; match + gym for Apple IPAs); they reuse FlakeHub-warmed pure intermediates (Rust via `cargo xtask xcode prebuild`).

## FlakeHub Cache (required)

Every Nix-installing job must:

1. `permissions.id-token: write`
2. `DeterminateSystems/nix-installer-action` with `determinate: true`
3. `DeterminateSystems/flakehub-cache-action@v3`

Registry publishes are a **separate** workflow (`flakehub-publish.yml`); see
[`flakehub-registry.md`](./flakehub-registry.md).

## Why the package matrix is curated

Push/PR **Gate: packages** builds only [`.github/ci-package-matrix.json`](../.github/ci-package-matrix.json): backends, weston/niri/shell, graphics validate, `wawona-linux-ui-bin`. **Not** `wawona-macos` / `wawona-appimage` / full iOS/Android apps. Those are **Build: products**.

## Job map (Gate: packages)

| Job | Layer | Why |
|-----|-------|-----|
| `ci-scope` | L0 | Path filter: `native` vs docs-only |
| `prepare-matrix` | L0 | Verify scripts + flake check; emit curated matrix (always) |
| `cargo-test-*` / `swift-test-*` | L1 | Language tests (Darwin jobs skip when `native=false`) |
| `build` (matrix) | L2 | Curated attrs + FlakeHub (Darwin cells skip when `native=false`) |
| `android-gradle-gate` | L2 (path filter) | Gradle `assembleDebug` + meson/shell |
| `verification` / workflow **Verification** | L1 | `verify-all.yml` on push/PR. Required check name **Verification report**. Surfaces: formal, heavy fuzz, cproof, Swift/Kotlin differentials, nix parse. Navigate: `docs/verification-matrix.md`. Pinned tools fail closed; unpinned research provers warn. |

`workflow_dispatch` always runs the full Darwin surface.

## Host Xcode pin (impure Apple builds)

Runners use `cargo xtask ci select-xcode`. **pinned**, not ânewestâ.

| | |
|--|--|
| Default pin | `/Applications/Xcode_27.2.app` (macos-27 image); any other major fails |
| Override | `WAWONA_XCODE_APP` or `WAWONA_XCODE_VERSION` |
| Missing pin | Fail closed (lists installed `Xcode*.app`) |

**Bump procedure:** update `XCODE_APP` in `xtask/src/ci/runner.rs` in a reviewed PR after confirming the GHA image ships that app. Expect impure weston/backend/product hash churn + XCTest cache misses. That is intentional.

**Runner OS:** all macOS jobs (Apple products, Android APK/AAB, Android Gradle gate, macOS e2e) run on **`macos-27`**, org-wide. Wawona requires the SDK 27 toolchain, and Android, which needs a macOS host (Linux fails `zsh-android` configure) but no particular version, shares the image.

FlakeHub caches **Nix store paths** only. It does **not** ship Apple platform SDKs (`iphoneos` / `iphonesimulator` / `appletvsimulator` / `watchsimulator` / `xrsimulator`). Keep `cargo xtask ci warm-sdk` + host Xcode.

`cargo xtask ci warm-sdk` runs on every Apple `xcodebuild` lane that can hit `-downloadPlatform`:

| Lane | Invocation |
|--|--|
| `product-build` ios-sim / `device-e2e` (in-job build) | `cargo xtask ci warm-sdk ios` |
| `product-build` apple-family | `cargo xtask ci warm-sdk <target>` (`ipados` / `tvos` / `watchos` / `visionos`) |

When the requested simulator SDK is already on the runner, the script sets `WAWONA_SKIP_IOS_SIMULATOR_PLATFORM_DOWNLOAD=1`. That skip is also required for **non-iOS** sim products: `wwn-toolchain` `build-app.nix` currently runs `-downloadPlatform iOS` for any SDK whose name ends in `simulator` (the watchOS flake noted in `release.yml`). Wiring is guarded by `cargo xtask verify apple-sdk-warm`.

## CI anti-patterns (do not reintroduce)

1. Confusing FlakeHub store cache with Apple SDKs / `apple-sdks.nix`.
2. Unpinned ânewest Xcodeâ (`sort -V \| tail -1`) in workflows.
3. Warming device backend when product needs sim (or the reverse).
4. Expecting FlakeHub to fix IFD / eval time. Hoist IFDs instead.
5. Serializing iOS GUI smoke behind AppImages/macOS/Android product jobs.
6. Rebuilding products outside `product-build.yml`.
7. Calling `product-build` from Watch: idle memory (or Watch: bundled clients) on the same tip_key as Gate: products. Tip concurrency cancels one caller before binaries exist. Push-path idle memory must use `products_ready` from Gate: products; schedule/dispatch use tip_key `leak-idle-*`, and Watch: bundled clients uses `bundled-clients-*` (both isolated from Gate's `product-build-<tip>` group).
8. Killing agent-device prepare daemon between `prepare` and `open`.
9. Re-planning completed curated-matrix / gate fan-out work.
10. Reintroducing Magic Nix Cache / Attic / Cachix / `cache.wawona.io`.
11. nixpkgs lineage drift across `wwn-*` without `follows` / `cargo xtask verify nixpkgs-lineage`.
12. Linking a stale `.build/backend/<sdk>` after `Cargo.lock` changes (re-run `cargo xtask backend <slice>` or delete it).

## Watch: idle memory

Memory plateau after product launch (not Instruments MCP; runners cannot use it;
iOS 26 sim Allocations are often empty). Runners use **simctl / adb+uiautomator /
direct macOS exec**. No agent-device CLI. See [testing/leak-idle-gate.md](./testing/leak-idle-gate.md).

Watch: idle memory runs independently by nightly schedule or `workflow_dispatch`.
It builds under tip_key `leak-idle-*` so it cannot cancel Gate: products. It is an
advisory diagnostic and does not affect product promotion.

```bash
# Local (same script CI runs)
WAWONA_IOS_APP=result-ios/Wawona.app cargo xtask lab leak ios
WAWONA_ANDROID_APK=dist/Wawona.apk cargo xtask lab leak android
WAWONA_MACOS_APP=result-macos/Wawona.app cargo xtask lab leak macos
cargo xtask lab leak summary   # prints LEAK_GATE_FAIL targets=â¦
```

CI: Actions â standalone **Watch: idle memory** (schedule/dispatch) â `Leak idle summary`
lists failing targets.

## Watch: bundled clients

Every Machines `kBundledClients` option Ã runnable platforms (nested `weston`/`niri` + demos).

```bash
cargo xtask lab matrix                 # all platforms
cargo xtask lab matrix ios android     # subset
WAWONA_MATRIX_CLIENTS="niri,weston" cargo xtask lab matrix ios
```

See [testing/bundled-clients-matrix-gate.md](./testing/bundled-clients-matrix-gate.md).
Summary prints `MATRIX_FAIL cells=ios/niri,android/vkcube,â¦`.

## Build: GUI smoke speed notes

- Fail-fast: one smoke/fuzzel attempt (no suite retries).
- Tip-only concurrency (see above): obsolete SHA gates cancel together; do not
  treat cancelled non-tip Gate: products runs as red for promote.
- Gate: products fans out product-build by product (`only: ios-sim|â¦`) so **iOS smoke
  starts when `product-ios-sim` is ready**. It does not wait for AppImages/macOS/Android.
- iOS CI lane: `cargo xtask lab smoke ios-ci` (one prepare for smoke; fuzzel reuses
  warm XCTest derived data; skipped on `pull_request` via `WAWONA_SKIP_FUZZEL`).
- iOS Mode B: Gate: packages runs
  `cargo xtask artifact ios-contract` (scanner + vphone `.ad` contract).
  Gate: products' `ios-modeb` job builds both channel artifacts on macOS:
  TrollStore `.tipa` and Sileo `.deb` are both checked at Mach-O iOS
  **15.0** (the `.deb` also declares `firmware (>= 15.0)`).
  This is a product build, not merely an archive repack.
  Gate: products runs `--mode-a` on the iOS and iPadOS simulator apps. Lab
  replay is `cargo xtask lab smoke vphone` against
  `vphone wawona-jb`. Xcode Simulator is not IOMFB or JIT proof. Mode B
  `.tipa` stays out of Ship: beta / TestFlight.
- **Nested niri/fuzzel** on GHA: iOS/Android lanes are advisory; **macOS nested
  niri is skipped** in Gate: products (runners SIGTERM mid-GUI and fail the job
  even with `continue-on-error`). Run `cargo xtask lab fuzzel macos` locally
  or via Watch: graphics nightly. Catalog smoke remains hard on the macOS lane.
- Same-session `prepare ios-runner` + `open` (do not kill prepare daemon before open).
- XCTest runner cache key includes Xcode version (via `cargo xtask ci select-xcode` outputs); hit/miss is logged.
- Product iOS sim builds only the simulator slices, so it does not force
  device or macOS native closures.
