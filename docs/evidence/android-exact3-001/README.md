# Android Exact 3 package closure: checkpoint 001

This is a package-admission checkpoint, not Android compositor support. The
native Wawona module uses an Android SurfaceView; it loads the product
library and explicitly reports that no client is attached. It has no input
sink or frame submission yet. No other platform's renderer is changed.

## Sources and observed gates

- Product parent: `b62f385be385f9d72a99cf50bbeb3f2d21e26611`.
- Exact framework: `0be9b7aa70e4313a5b7e77402a4897b6b3cb431f`.
- North Star behavioral parity: `2e624ed50819f959ce5890cb47c84105f776b25e`.
- Source sibling for Cargo dev manifests: Wawona/framebuffer-replace
  `5ae418aafcb011153f3fdefa19e8cc741f1918b7`.
- Toolchain: Linux x86_64, OpenJDK 21, Android NDK 29.0.14206865,
  Clang 21.0.0, API 24, arm64-v8a. NDK archive SHA-256
  `4abbbcdc842f3d4879206e9695d52709603e52dd68d3c1fff04b3b5e7a308ecf`.
- XKB (X Keyboard Extension) dependency: exact existing recipe,
  31 C files compiled with NDK Clang, archive produced and linked with
  undefined-symbol checking. The linked probe is ARM64 ELF64 ET_DYN
  and depends on Android libc.so and libdl.so. The probe is **not**
  libwawona.so, has not executed on Android, and is not product proof.
- The 2 isolated pure Rust tests for NDK host selection and binary admission
  were executed using the unchanged helper/test source extracted from the new
  xtask files in a small Cargo test harness. Both passed. Full xtask
  compilation was interrupted at exit 130 while building dependencies due
  to a shared workspace storage floor (1.3 GiB remaining); no full xtask
  compile result, product core link, Kotlin compile, APK, startup or screenshot
  is claimed.
- No Android platform/build-tools, Kotlin compiler, adb, attached device, or
  KVM device was available in the verification workspace.

## Next build

Use a dedicated Android SDK with the exact platform/build-tools and NDK versions
in the product toolchain and the pinned Exact source recipe. On Linux, obtain
the pinned NDK archive from
[Android NDK downloads](https://developer.android.com/ndk/downloads); the
Linux x86_64 host is verified for the recipe probe.

Check out the three pinned public repositories in sibling directories named
`Wawona`, `exact`, and `framebuffer-replace`. Install the product nightly
and Exact stable Rust with their Android targets and the Exact recipe's
supported Kotlin compiler, SDK platforms and build-tools. Use a fresh
Android SDK with only the selected NDK (the pinned Exact builder currently
chooses the most recent installed version). With `ANDROID_HOME` and
`EXACT_ROOT` set:

```sh
cargo test --manifest-path xtask/Cargo.toml android_
cargo xtask deps get android --build
cargo xtask backend android --profile release
cargo xtask build android
```

The new product path stages `.build/exact3-android/wawona.apk` and rejects
missing core, wrong ARM64 shared-object architecture, or unequal packaged
core bytes. Exact's native APK builder also aligns, signs and verifies its
debug-signed APK. This is not a store-ready release: signing, AAB (Android App
Bundle), Wear OS and other ABI (application binary interface) outputs have
independent gates.

Before installing, record `llvm-readelf -h -l -d` and
`llvm-nm --dynamic --defined-only` output for the actual product core. Require
all dependencies present or available from documented Android NDK APIs; check
16 KiB ELF LOAD alignment and APK alignment. Record SHA-256 for the library and
APK. Then use an ARM64 handset or ARM64 emulator, not the existing x86_64
emulator job. On an isolated test device use `adb install -r`, resolve the
actual launcher, start it, record the device profile, screenshot the Machines,
Settings and compositor views, and inspect logcat for native library loading.
The updated run path no longer uninstalls existing app data and resolves the
launcher from the installed package.

An honest loaded-library status does not satisfy the frame gate. Continue by
connecting the native Android surface lifecycle to the shared Wawona core,
authenticated remote transport/seat, actual client frames, IME (input method
editor), touch and pointer input, back/lifecycle/persistence, tablet and fold
resize, hardware buffer import and display modes. Verify each independently
with real client pixels and logs. Reference
[Android SurfaceView](https://developer.android.com/reference/android/view/SurfaceView),
[Android adaptive design](https://developer.android.com/develop/ui/compose/layouts/adaptive),
and [Android ABI guidance](https://developer.android.com/ndk/guides/abis).
Do not use a WebView, a screenshot as a renderer, or global protocol claims.
