# Web bridge v2: immutable shared-buffer ownership and real client bring-up

This is the next engineering checkpoint after verified v45 product UI
(`exact3-web-004`). The existing v1 bridge allowed the producer to rewrite
pool offset zero before its host finished copying. The control ABI is now
explicitly version 2. Both endpoints must agree on the version and pool size;
v1 peers and unsupported messages are refused, not silently downgraded.

- A producer sends Hello and waits for HelloAck before writing any pool
  bytes. A validated commit has one exact (surface, sequence, offset) receipt.
- The consumer validates geometry, monotonic sequence, bounded line and
  region before allocating, copies all bytes into an owned Vec, then ACKs.
  The receipt is **buffer ownership release, not a display/presentation fence**.
- The producer cannot submit its next frame while the receipt is outstanding.
  Any I/O/bad-receipt failure poisons the session and prevents further writes.
- Existing pool files cannot be resized by another opener; new Unix files are
  mode 0600. Web control and pool paths require private 0700 parent directories.
  The local producer/control path is trusted same-user IPC, not exposed to
  remote clients. Multi-guest launch script now uses per-session pool paths.
- All in-tree native consumers (bridge host, macOS FFI queue, Mac xtask proof)
  use the same copy-before-ACK implementation, with exclusive pool ownership.
- Web producer disconnect revokes queued/cached frames, closes viewers, and
  rejects late encoder completion. PNG conversion unpremultiplies actual
  Wayland ARGB8888 to straight PNG RGBA.

## Real-Wayland guest

`wawona-bridge-wayland-guest` is an opt-in Linux guest executable using the
existing WawonaCore and Smithay. It starts a private dedicated Wayland socket,
drains the actual core-owned present queue and passes **only** the selected
single window/surface CPU SHM to the bridge. It supports opaque XRGB and
premultiplied ARGB8888. It explicitly refuses second toplevels/surfaces,
popups, nonunit buffer scale, unsupported GPU buffer types and malformed
geometry. It does not expose a network listener or claim compositor display
feedback. One newest unsent frame plus one in-flight frame bounds its worker.
The browser remains authenticated read-only; seat input is not implemented.
The Linux guest supplies the real system XKB data tree through WawonaCore's
validated lab resource path; use `--xkb-dataroot` for a native nonstandard
prefix. No built-in fake keymap is admitted.

The hosted test builds the real Wawona application, actual core and actual
xdg-shell/wl_shm client, not a replacement compositor, and checks both real
client commits (yellow, then four oriented quadrants) across Chromium,
Firefox and WebKit desktop/touch-phone. The client must receive a real
`wl_buffer.release` before it reuses its own Wayland buffer. Each browser
must reject the wrong token, show correct pixels through v2, survive canvas
resize and clear its image when the actual producer ends. No stream input
sends are allowed. The separate synthetic host/guest test checks 120 exact
buffer receipts over real Unix IPC. This test and screenshot evidence are
**pending until hosted execution completes**.

## Local evidence as of this commit

- Rust 1.100.1, isolated locked source fixture: 9 library and 7 WebSocket
  host tests passed (16 total), including real TCP duplex copy/ACK order,
  blocked producer, bad ACK rejection, immutable old bytes, buffer limits,
  ownership, old peer refusal, producer end/cached frame revoke and
  premultiplied conversion.
- Actual standalone guest-agent binary built from its locked manifest.
- Genuine WawonaCore guest passed `cargo check --locked --bin
  wawona-bridge-wayland-guest` with actual sibling framebuffer-replace
  `5ae418aafcb011153f3fdefa19e8cc741f1918b7` and actual Terminal
  symlink sources `607f3f12acdc910726e4d852207d034510207cd7`. The shared Linux
  core's pre-existing untyped Darwin peer variable was corrected with
  a platform-only declaration. No stub source was generated.
- The standalone real WawonaCore guest and actual xdg/wl_shm client also
  linked locally (`cargo build --locked --bin wawona-bridge-wayland-guest
  --example web-shm-client`, 5m59s for the initial sources).
- Actual local Unix listener bind failed `Operation not permitted (os
  error 1)` even in the authorized cloud execution. Browser and actual
  Wayland runtime are a separate hosted acceptance gate.
- Mac FFI and xtask migrated at source level; actual macOS runtime not
  claimed. Rebuild both endpoints together after upgrading v1 to v2,
  and use a new private pool path if an old pool was world-readable.

Reproduce shared tests:
```sh
cargo +1.100.1 test --locked --manifest-path apps/wawona-exact3/tests/bridge-fixture/Cargo.toml --lib --bin wawona-bridge-host
```

Remaining: actual end-to-end hosted receipt and screenshots, broader real
client/app coverage, GPU/remote transport capability, scoped authenticated
seat routing/input release and revocation tests, full accessibility and
platform/native device proofs. No North Star platform verification claim.


## Hosted v45 bring-up failures and verified intermediate gates

Run [51842286765](https://github.com/Wawona/Wawona/actions/runs/51842286765)
built the real guest and client and passed all 120 actual Unix control
commits (host recorded seq 119, n=120). Actual guest initialization stopped
on missing XKB database. The subsequent Linux resource fix in
`de3ce038` passed the real WawonaCore guest start in all six profiles
of run [51842776923](https://github.com/Wawona/Wawona/actions/runs/51842776923),
and actual Unix ownership passed again. The browser could not start
navigation because the artifact handoff omitted Exact's mandatory adjacent
publication receipt, which the server correctly refused. The artifact
handoff now includes the original `web-dist.json` and original absolute
output directory (no rewriting or bypass of Exact's artifact validation),
and server readiness fails closed. Actual client pixels remain unproved
until the next hosted result.
