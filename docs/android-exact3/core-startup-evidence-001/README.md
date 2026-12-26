# Native Android XKB resource and compositor startup proof

Candidate stacked on the isolated Android x86_64 integration draft, not production.

Previously verified idle JNI did not start the compositor. WawonaCore::start refuses a missing or malformed XKB database, and Android has no desktop /usr/share/X11/xkb or writable /tmp contract. The native Android host must install real data and choose a private runtime before the core's one-time initialization.

The portable Rust stage uses the existing xtask dependencies and the official [Ubuntu Noble XKB data package](https://packages.ubuntu.com/noble/all/xkb-data/download), version 2.41-2ubuntu1, SHA-256 5f0a5188398b606d723f1bed48ee38c11eaeb98357ab29a3bf33c451056815d1. It verifies the exact archive before extraction, accepts only bounded paths below the XKB data tree, materializes relative aliases, includes upstream package copyright, and emits deterministic raw JSON AAR resource. No arbitrary executable or permission contribution. The Exact Android resource pipeline must admit the generated provider AAR, bind actual resource bytes, and package the resource. Source pin is an initial real proof; all-device production pin convergence remains separate.

Local isolated Rust harness using the identical direct dependency versions from xtask:
- Actual official .deb independently downloaded and SHA checked.
- Negative unsafe path / wrong source hash test passed.
- Real pinned package roundtrip separately executed (explicit ignored test opt-in) passed. 294 data/licence entries, original relative aliases preserved by real byte copies, deterministic AAR 584,558 bytes SHA-256 c590d44c9336c99ac30d4c0c616beeb83ebbfbea1e96f341d31ea4b4c1b16446; resource JSON 776,797 B. This local transitive lock differs from full xtask and is not a canonical package proof.
- Native product candidate and actual canonical Android package not yet verified.

The Kotlin host verifies its resource payload hash, restores actual private data, sets WAWONA_XKB_DATAROOT, XDG_RUNTIME_DIR and TMPDIR before any core access, and performs the native start/bind/process/stop/remove probe on a worker. Visible status explicitly says no Wayland client attached. No frame-ready event, simulated pixels, or scanout claim. Actual emulator startup, independent local xdg-shell client SHM pixels/input, GPU, remote transport and physical hardware remain open.
