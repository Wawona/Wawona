# Native Linux pointer candidate: source and local tests

Baseline Wawona #258 5ef9bfc37f508f403215332710304b9bc56c4629, Exact #3 e7abe9d7a231bafac10007bb972b05275a495d9a. Shared version-2 bridge source pinned to Web e072ab792cf7d7268edb5c84d7c90dd02ec29c30; preserve Linux private isolated Wayland socket. Existing Darwin consumer source, guest-agent and xtask Mac proof consumer migrated to v2 so no mixed wire versions. Mac behavior, physical device and GPU are not verified here. Linux stock Smithay 0.7.0 remains pinned; the common touch cancellation patch is not needed for this pointer-only gate. Cargo locks unchanged.

Actual local pinned Rust 1.100.1:
- `cargo test --locked --offline -p wawona-bridge --features read-only-viewer --lib --bin wawona-bridge-host -- --nocapture`: 29 library + 11 host tests pass, including actual loopback TCP WebSocket grant/move/press/release ordering with explicit receipt synchronization.
- `cargo check --locked --offline -p wawona-bridge --features read-only-viewer --example linux_native_cpu_producer --test read_only_viewer_host`: passed.
- `cargo check --locked --manifest-path crates/wawona-guest-agent/Cargo.toml`: passed.
- Python AST and workflow shell syntax checks: passed. Three archived actual native window screenshots replayed the measured 480px height correctly.

Candidate requires authenticated frame-view token plus distinct explicit pointer token, only primary native mouse/touchpad input inside aspect-fit image, bounded command queue, release on input cancellation/focus loss/unmap/geometry change/session close. Real authored product candidate uses stock GTK controls and does not persist seat token. Actual provider build, real Wayland guest, native GTK product pointer action and causal client pixel change are pending hosted free CI; present local TCP test is not Wayland or native device proof. Prior local AF_UNIX policy denial means hosted test is necessary. Preserve previous read-only native product receipt. No touch, keyboard, GPU, or full Linux support promotion.
