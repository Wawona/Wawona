# Darwin-only peer lookup compile gate

Base: Wawona a806fd01d8ec8bf3710bef1b50cfcd86827bf4b7 (#289).
Source: src/core/compositor.rs, accept_connections.
The only reader of peer is the macOS-gated darwin_ipc::note_client call.
The previous non-macOS branch inferred an unconstrained None, causing E0282
in actual Linux CI (WLCS run 52163994593). Gate the entire peer binding under
the same macOS condition; the macOS call remains unchanged and other systems
do not evaluate or bind peer.

## Target compiler negative and positive controls

Rust 1.100.1 (20ddd0171), aarch64-apple-darwin host. Compiled an isolated
fixture containing the exact old and amended binding and the macOS-only
consumer. The fixture's input was a UnixStream; the Darwin peer and note
functions were signatures-only stand-ins, not a real runtime test.
```text
target                      original  amended
aarch64-apple-darwin         0         0
aarch64-linux-android        1 E0282   0
aarch64-apple-ios-sim         1 E0282   0
```

Command for each fixture:
```sh
rustc +1.100.1 --edition=2024 --crate-type lib --emit metadata \
  --target "$target" "$fixture" -o "$output"
```

The old binding reproduces E0282 on two actual non-macOS compiler targets;
the guarded binding type-checks on all three. This proves the isolated
conditional typing correction only. Linux WLCS and full product/native
package builds must still run on the candidate. The separate framebuffer
dependency API and packaging blockers are not addressed here.
