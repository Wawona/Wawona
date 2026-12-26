# Web Exact 3 checkpoint 022: native single-touch candidate

This checkpoint proposes an explicit separate touch grant in an authenticated, generation-and-surface-scoped browser session. It uses real trusted browser touch pointer events, bounded contact transitions and the guest compositor's native touch seat entry points; ordinary mouse emulation remains distinct. Single contact only; invalid transitions, revoke, expiry, producer replacement and disconnect reset held state. No IME, multitouch, physical-device, hardware-GPU or general Wayland protocol support claim.

Local verification on Rust 1.100.1:
- Isolated pinned bridge fixture: 23 library + 11 host tests passed; `cargo test --offline --locked --manifest-path apps/wawona-exact3/tests/bridge-fixture/Cargo.toml --lib --bin wawona-bridge-host`.
- Browser fixture example built; `cargo build --offline --locked --manifest-path apps/wawona-exact3/tests/bridge-fixture/Cargo.toml --example browser_fixture`.
- Native Wayland witness compiled in an isolated standalone pinned fixture; browser module and test passed Node syntax checks.
- All unchanged library/manifest/lock blob hashes matched preceding product head 4061e0d334942266718dd38503c7c1c8874d21fc.

Hosted actual product, guest/core build and native client callback/pixel proof are pending. The workflow extends the previous verified 24 browser profiles with six separate opt-in touch profiles and a Chromium native cancellation probe. Tests require exact actual client down/up/frame and cancel receipts before causal frames, independent read-only denial and release checks. No native touch gate is promoted from local model tests.
