# Android Exact 3 APK admission attempt: checkpoint 003

The verified core from checkpoint 002 is unchanged. This checkpoint improves
clean-checkout testing and provisions a reproducible native Android packaging
toolchain. **No APK, native app launch, frame, input or physical device is
verified.**

## Full xtask test gate

`cargo test --manifest-path xtask/Cargo.toml android_` first failed before
running any tests. Two unrelated macOS tests had compile-time includes of
untracked files: `.deps/macosx/slice.json` and a missing link-order fixture.
The real macOS slice integration test now reads the same actual slice at
runtime and still fails if the file is absent when selected. The pure
link-order regression has a self-contained fixture. This keeps the test
assertions and no fake macOS artifact is introduced.

Rerunning the full actual repository harness on Linux exited 0 with three
tests passing, zero failing, 36 filtered out: NDK host admission, ELF ABI
admission, and Android machine preference rewriting.

## Actual packaging inputs

- Official API 36 platform revision 2 and build-tools 36.1.0 installed
  from Google's repository metadata, source archive checksums matched.
  Actual aapt2 version 2.20-14042983.
- Kotlin 2.3.0 compiler from JetBrains release v2.3.0:
  official SHA-256 matched and `kotlinc -version` succeeded.
- Reused existing Exact stable 1.100.1 toolchain. Added ARM64 Android Rust
  target and confirmed WebAssembly target already installed.
- Local workspace Java runtime included genuine JDK 21.0.13.1 compiler and
  jar tool modules but was missing executable launchers. Small isolated
  wrapper launchers invoked `jdk.compiler` and `jdk.jartool`; both reported
  version 21.0.13.1, and an actual Java source compiled and ran. Hosted
  workflow uses a normal full JDK 21 instead.
- `cargo +1.100.1 fetch --locked --target aarch64-linux-android --target
  x86_64-unknown-linux-gnu --target wasm32-unknown-unknown` exited 0 after
  reusing the identical pinned local ibex3 checkout
  `6381469ece305b844ff4eecf5da7595607cf2143`. No alternate framework revision
  or code override.

## Package attempts (interrupted, not fail/pass of product)

Two canonical `cargo xtask build android` runs started recompiling unchanged
core dependencies after the packaging environment changed; both were
interrupted with exit 130 to avoid redundant resource use. We then isolated
the actual source package stage by copying the unchanged product Contract,
resolving only its two Exact Rust seam paths, and staging the verified native
core into the declared Android module. SHA-256 and `cmp` proved the staged
library exactly matches checkpoint 002.

The pinned framework's `sh android/hybrid/build.sh <staged app> --out
<apk> --profile release --core` began its host compiler dependency build;
it was interrupted with exit 130 as shared workspace free space reached
3.1 GiB. The resulting APK does not exist. No Contract build result or Kotlin
compilation result was reached here.

The draft's scoped hosted public job now independently builds and verifies
the core, then builds the actual product APK on a fresh runner with the
pinned native toolchain, explicitly compares the packaged core bytes to the
newly built product core, and verifies APK alignment and signature. It has
no emulator and makes no runtime claims. Until completed receipts exist,
APK and all later gates remain unverified.
