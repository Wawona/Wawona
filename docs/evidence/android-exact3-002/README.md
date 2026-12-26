# Android Exact 3 canonical core build: checkpoint 002

This supersedes the interrupted source build in checkpoint 001. The real
Wawona compositor Rust library now cross-compiles for Android arm64-v8a in
the product's canonical release path. It is not a native Android launch,
APK, frame, client interaction, or hardware proof.

## Source closure and actual build failures

The two remaining unconditional legacy terminal ABI source files are
tracked symlinks into `.deps/src/terminal/src`. The pinned full source
slice in GHCR returned HTTP 401 for anonymous access. The terminal product
is retired, but these two existing C/UniFFI files are still linked by the
core. Android now obtains only the original MIT-licensed files from the
immutable public Wawona/Terminal revision
`607f3f12acdc910726e4d852207d034510207cd7`; both SHA-256 checks are mandatory.
No terminal engine, Waypipe, or new terminal feature is restored. Exact
raw URLs were fetched independently and both hashes matched. The local
canonical build consumed these same verified files from the pinned Git
objects.

The first actual Android release build reached the Wawona crate and failed
with E0282 in `src/core/compositor.rs:611`: an unused, unconstrained
`Option` variable was defined as `None` on non-macOS hosts. The correction
scopes Darwin peer tracking to macOS, where it is consumed; no synthetic
peer identity is introduced into Android or Linux. The next canonical
release build exited 0.

## Observed results

| Gate | Command or observation | Result |
|---|---|---|
| Dependency build | `cargo xtask deps get android --build` | exit 0; 31 pinned xkbcommon C sources |
| Core build, first attempt | `cargo xtask backend android --profile release` | exit 1; E0282 |
| Core build, corrected | same command, no release optimization overrides | exit 0; optimized release, 1m 47s for retry |
| Linked product | `target/aarch64-linux-android/release/libwawona.so` | 14,908,808 bytes |
| Staged product | `.build/backend/android/jniLibs/arm64-v8a/libwawona.so` | byte-identical to fresh output, `cmp` exit 0 |
| ELF (Executable and Linkable Format) | NDK `llvm-readelf -h -l -d` | ELF64, little-endian, AArch64 ET_DYN, all three LOAD segments 0x4000 aligned |
| Dynamic dependencies | same ELF dynamic section | Android `libdl.so`, `libc.so` only |
| Actual product symbols | NDK `llvm-nm --dynamic --defined-only` | New / Start / PopPendingBuffer / Stop / Free exported |
| APK | Not yet built | blocked/not-run |
| Runtime, physical device, frame, input | No execution | not-run |

The canonical xkbcommon archive is 443,006 bytes, SHA-256
`a9982c11741b40f55c7911355701e4f8e1bc51b14c7188870caf120029e00861`.
The actual linked and staged core SHA-256 is
`b6c484285eaf5a12cc1ff02ba37cf6ec3e169ad6fc69e11946e2c8a830a510ba`.
The exact bytes are not checked into source control. See the ELF and symbol
receipts in this directory.

Build host: Linux x86_64, NDK r29 (29.0.14206865),
`aarch64-linux-android24-clang` 21.0.0, Rust nightly-2026-10-23,
2 Cargo build jobs, no incremental builds. The committed product Cargo.lock
and the resolver's copy compared equal. The release build emitted 253
library warnings; no warnings are treated as a passing runtime assertion.

The new hosted core admission workflow is a second independent
cross-compilation path on the public Ubuntu runner. It does not emulate or
claim device results. The native Android module has not yet been compiled
or launched. The next P0 remains creation and independent inspection of the
actual Exact APK with this core, then ARM64 handset/tablet installation,
native lifecycle, real client frame/seat/input, accessibility and hardware
checks.
