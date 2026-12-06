# Android upgrade guardrails

Product Android builds go through Exact (`cargo xtask build|archive android`).
Root `android/app/build.gradle.kts` is deleted.

## Gradle JVM (JBR)

Android Studio and local Gradle must use **JetBrains Runtime 21**
(Studio embedded JBR, JDK table name `21`). Linux Nix assemble uses
`jetbrains.jdk-no-jcef-21`. Darwin Nix sandbox cannot use nixpkgs JBR
(Linux-only platforms). Do not export Nix `JAVA_HOME` into Studio.
See `docs/agent-rules/wawona-android-jbr.md`.

## Scope Triggers

Treat a PR as an Android upgrade PR when any of the following change:

- `wwn-toolchain` → `dependencies/android/sdk-config.nix` (canonical;
  Wawona reads via `nix eval .#wwnSdkConfigPath --raw`)
- Exact `host/android` Gradle / NDK pins
- `wwn-toolchain` → `dependencies/toolchains/android.nix`
- `wwn-toolchain` → `dependencies/toolchains/android-cmake.nix`
- `.github/scripts/verify-android-config.py`

## Pre-upgrade Checklist

- [ ] Confirm target change set (SDK, NDK, build-tools, CMake/toolchain behavior).
- [ ] Update `wwn-toolchain` → `dependencies/android/sdk-config.nix` (canonical).
- [ ] Keep Exact `host/android` values aligned to sdk-config.
- [ ] Run `cargo xtask deps get android` + `cargo xtask build android` locally.
- [ ] Run `python3 ./.github/scripts/verify-android-config.py`.
- [ ] Run `cargo xtask ci baseline` (or `python3 ./.github/scripts/ci-failure-baseline.py`).

## Platform Smoke Validation

All four host platforms must complete smoke gates before merge:

- [ ] `linux-x86_64`
- [ ] `linux-arm64`
- [ ] `darwin-arm64`
- [ ] `darwin-x86_64`

Required smoke outputs:

- Android deps slice (`cargo xtask deps get android`)
- Exact Android host build (`cargo xtask build android`)

## Blocker Signatures

The following signatures are release blockers for upgrade PRs:

- `toolchain_path_missing`
- `neon_builtin_mismatch`
- `gradle_daemon`
- `gradle_oom`

## Acceptance Criteria

Upgrade is accepted only when all are true:

1. `verify-android-config.py` passes on CI prepare jobs.
2. Baseline artifact (`ci-failure-baseline.md` + `.json`) is produced when baseline jobs run.
3. Blocker threshold job reports zero blocker signatures on the current run.
4. No new High-severity Android signature appears in the 10-run comparison
   window after merge.

## Pins

Keep Exact `host/android` NDK / compileSdk / targetSdk aligned with
`wwn-toolchain` sdk-config (`.#wwnSdkConfigPath`). CI `setup-xtask`
installs the Exact NDK pin (or `ANDROID_NDK_VERSION`).

## Hard rejects

- Reviving root Gradle as the product host
- Claiming Android Studio on a deleted `android/app` tree is the ship path