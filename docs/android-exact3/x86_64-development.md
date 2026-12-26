# Native Android x86_64 emulator development slice

This is an isolated development candidate. Its two-parent source merge uses the genuine common base b62f385be385f9d72a99cf50bbeb3f2d21e26611, shared Wawona #257 head 3b709512c1a49134ac7acf986e5345c4dac3c516 and existing #261 ARM64 head 9643c3d877b774364db761519a95b9fa0d1f0b01. The existing ARM64 verified signed APK and both original PRs remain unchanged. The exact pin is the ABI-only forward-port Exact #6 710f60b1c9832243a1d5fce3bc41ff1498f27e54, directly on existing shared #2 pin 75bdb420d9406ffa33b0328dfd855e8c7a7094ab; the product refuses x86 packaging if the shared pin changes beneath the candidate.

## Explicit source development build

Use the pinned Android NDK 29.0.14206865, Exact verifier NDK 27.1.12297006, SDK36/build-tools37, Wawona pinned nightly and the Exact stable1.100.1 toolchains, each with the x86_64-linux-android standard library. The source workflow installs these on standard public hosted Linux and checks the pinned framebuffer/source closure. Use the actual pinned Exact source checkout via EXACT_ROOT.

```sh
cargo xtask deps get android-x86_64 --build
cargo xtask backend android-x86_64 --profile release
cargo xtask build android-x86_64
```

For a complete build, the last command already executes the dependency and backend stages; don't rebuild them in a separate hosted job. Its dependency archive is explicitly x86_64, with ABI metadata/content-key/actual ELF archive-member validation. Native backend outputs are under .build/backend/android-x86_64 and the signed product APK target is .build/exact3-android-x86_64/wawona.apk. ARM64 still uses its existing android paths/command; native emulator ABI is never selected implicitly. The package rejects mixed ABI or wrong ELF machine and checks the embedded native core is byte-identical to the staged artifact.

The Android native module probes actual JNI calls to construct and free an idle Rust core. This is not a compositor start, native frame, Wayland session or hardware-import claim. The new hosted run checks the actual ELF magic/machine/ET_DYN, exports (including this JNI symbol), alignment, signature and byte identity. Runtime proof must separately demonstrate real JNI load/probe, visible handset/tablet UI, Wayland client pixels, native input/IME, lifecycle, graphics capabilities, and explicit device identity. Until then those gates remain not-run. Neither a signed APK nor a framework demo certifies Wawona product runtime.

Exact Wear x86_64 prior evidence establishes the native ABI and signed emulator boot, but its system onboarding overlay blocked visible app UI. This product proof uses a separate Android x86 emulator slice, not a repackaged ARM64 binary or translated runtime. No physical-device support promoted.