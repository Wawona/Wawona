# Actual native Android compositor start/bind/stop/remove runtime proof

Run [51947517751](https://github.com/Wawona/Wawona/actions/runs/51947517751) success; actual harness 168a79e02c79c10096e0f4046c432c3e8a524968; signed immutable startup APK from source 8d919af43975c56938bfbb37b032353aa0fc2a92 and Exact 710f60b1c9832243a1d5fce3bc41ff1498f27e54, SHA-256 eb7e9353526c4822c32cd5db138cf7c51e49aa9b36cf6f1d1a99af5b7f97541f.

Independently verified artifact [17912271551](https://github.com/Wawona/Wawona/actions/runs/51947517751/artifacts/17912271551), ZIP SHA-256 8f75ddac1527ba066304dc355d43b08989f8cc563b2ace02caba7657aa0070ef. Actual Google APIs Pixel7 API36 x86_64 Android SDK emulator, 1080×2400 KVM software graphics, SDK fingerprint google/sdk_gphone64_x86_64/emu64xa:16/BE2A.250530.026.F3/13894323:userdebug/dev-keys. No physical hardware.

Actual app launched, resumed and actual navigation to Start Bridge sample. Verified 21 screenshot/paired hierarchy hashes and 7 original screenshots. The visible proof label confirms Native Wayland core started and stopped; no Wayland client attached. Native log confirms actual bundled XKB payload hash df7397ad3636b7a6c59d9efbc2ba7c3a95714fc27444691cfe98703178cb5f38 installed 294 entries with app-private runtime. Idle JNI=1, startup/teardown JNI=1. The actual source nativeProbeStartStop checks real started/is_running state, native Unix socket metadata, core process events, stop, !running, and socket removal. No actual Wayland client, client pixels, frame acknowledgment, remote transport, input, hardware import or physical scanout has been demonstrated.

This passes the narrow observed core startup gate and allows an explicitly local protocol witness next, not production connection or platform certification.
