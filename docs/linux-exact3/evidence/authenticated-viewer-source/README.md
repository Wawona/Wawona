# Shared authenticated read-only CPU viewer, source checkpoint

This is a candidate implementation, not a new platform support claim. It advances native Linux from an independent GtkPicture local development fixture toward the actual Wawona Start/Close session surface. The product Contract remains pinned to v54 with the already reviewed Linux-responsive patch. The selected machine's real ID is the bridge session; no implicit arbitrary shell launch or anonymous endpoint.

## Security and scope

- Shared Rust client uses tungstenite 0.30.0, handshake-only, and already pinned png 0.17.16. The actual root Cargo resolver added exactly ten packages and removed/upgraded none. The feature is enabled for Linux native core only; other hosts can opt in later. The existing listener's session identity predicate is now shared by the client.
- Plain WebSocket accepts only literal loopback (localhost mapped to IPv4 loopback), selected session path, explicit port, and a separate nonpersistent URL-safe token. Remote use requires an independently authenticated tunnel; direct plaintext remote addresses, query credentials and incorrect session welcomes are refused.
- Explicit negotiated subprotocol and matching authenticated welcome precede any frame. Bounded PNG dimensions/decoded bytes, one latest owned CPU frame, cancellable per-view worker, no remote keyboard/pointer/touch or GPU claims. Errors never contain credential values or peer text.
- Native GtkEntry/GtkPasswordEntry controls are explicit; password clears before networking and is never persisted. Actual Wawona profile Start creates the surface; Close session disposes it and must release the TCP connection.
- The native causal proof uses the same canonical linked core and actual Wawona bridge host. A stock gtk4-demo Wayland client produces one immutable real wl_shm frame through the shared pool; it is not a synthetic rendered frame, and the producer never overwrites its pool bytes. This is a read-only first-frame gate, not input or multi-surface integration.

## Local verification, 2026-12-26
- Actual Wawona root workspace pinned 6454ae8f969ade781e4839ba3405a7d5e66cb1ec, immutable framebuffer-replace 5ae418aafcb011153f3fdefa19e8cc741f1918b7, Rust 1.100.1: `cargo test --locked --offline -p wawona-bridge --features read-only-viewer --lib read_only_viewer` returned 0, 3/3. Real TCP RFC6455 synthetic peer (auth before pixels, real PNG decode) passed.
- Real workspace `cargo check --locked --offline -p wawona-bridge --features read-only-viewer --bin wawona-bridge-host --example linux_native_cpu_producer --test read_only_viewer_host` exit 0. This does not link the real core or run the producer.
- Isolated native FFI ABI probe compiled with same pinned viewer code and 4/4 tests (including real owned RGBA frame free). Not a core integration receipt.
- Actual bridge host integration subprocess on this cloud environment started its authenticated loopback listener, then failed to bind its private AF_UNIX control socket with `Operation not permitted (os error 1)`. Local actual-host integration is blocked, not passed. The same exact test requires the free native Linux runner.
- New actual GTK provider and canonical core library are not yet built or launched. Pending hosted core ABI/ELF/link/no-op, bridge host test, scoped actual product Start/Connect/frame pixel comparison/Close session. Native semantic symbol assertion from run51976626345 is separately failing; no status promotion.

Previous actual user-shell search proof remains immutable at native-search-51976626345: fuzzy shared matching retains Apple Container for Travel laptop and the selected wide detail can remain Desktop Linux while filtered out of the list. Shared product ranking/selection policy is a separate UX question; no Linux-only change was made.
