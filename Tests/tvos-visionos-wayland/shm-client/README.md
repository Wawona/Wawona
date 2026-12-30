# SHM tip client

The tip crate embeds an in-process Wayland `wl_shm` demo client
(`tip-compositor/src/demo_client.rs`) that:

1. Connects to the tip AF_UNIX socket
2. Sends `wl_shm.create_pool` with a real file descriptor via SCM_RIGHTS
3. Commits a **magenta + white-X** 320x240 ARGB buffer

The tip compositor receives the fd with Darwin-safe `recvmsg` (no
`MSG_NOSIGNAL` / `CMSG_CLOEXEC`), `mmap`s the pool, and presents those
pixels through Metal. Host checker injection is fallback only.

## Verify

```sh
cargo test --manifest-path tip-compositor/Cargo.toml --lib demo_client_presents_magenta
./scripts/prove.sh tvos
```

A correct present is magenta with a white X, not the teal/brown checker.

External clients (weston-simple-shm, Python `wl_shm_handshake_client.py` from
PR #296) can also connect to `$XDG_RUNTIME_DIR/wayland-0` once the tip host is
running.
