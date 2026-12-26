# Android x86_64 emulator evidence 002

An actual verified signed Wawona APK launched on official Pixel 7 and Pixel Tablet Android API 36 x86_64 SDK emulators. These are **native emulator results, not physical devices**.

- Pixel 7: Machines, Settings, Display, return, machine inspector and native idle-JNI probe all passed. The real log records JNI result 1. No Wayland client attached; the probe surface deliberately says so.
- Pixel Tablet: Machines, Settings and Display passed. The prior harness incorrectly issued OS Back instead of using the observed Done button in the wide split view, exiting to launcher. No tablet JNI result. The corrected retry is tablet-only.
- Independent verification: all 27 captured PNG/XML hashes verified against the original artifact. Raw PNGs retained unchanged. Raw hierarchy/action receipt archive SHA256 `2bb6bf3692c4756da91d04a74e2fadf908ce0ebe69651554c8c19d4ed7639705`.

The screenshots are not Material 3 Expressive acceptance. They reveal poor white-on-light status-bar contrast and a Mac-specific phrase on the Android tablet inspector. The visual design still needs native Android control/UX review. A valid JNI probe is not a frame, client transport, hardware import, input or release claim.

[Original hosted run](https://github.com/Wawona/Wawona/actions/runs/51930348277) · [Original artifact](https://github.com/Wawona/Wawona/actions/runs/51930348277/artifacts/17905911650) · [Manifest](manifest.json)
