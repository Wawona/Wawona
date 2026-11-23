# macOS Apple Container Firefox (Wayland)

Operator smoke: run Firefox as a Linux Wayland client inside an Apple
Containerization VM (`wwn-containerd`) and present it on Wawona via waypipe
vsock into iland. Same pattern as `docs/testing/commands.md` (OCI + waypipe)
and `scripts/macos-container-gui-smoke.sh`.

## How to run

```bash
# 1) Wawona tip compositor up (wayland-0)
eval "$(WAWONA_TEST_REBUILD=1 cargo xtask tip macos)"   # or open tip app
# socket: /tmp/wawona-$UID/wayland-0

# 2) Apple container apiserver + kernel (once per host)
container system start
# kernel: ~/Library/Application Support/com.apple.container/kernels/default.kernel-arm64

# 3) Guest waypipe tree (once). Product path is waypipe-over-vsock; vsock alone
#    is not a display path.
nix build .#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
# or: nix build path:../wwn-containers#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
export WAWONA_WAYPIPE_GUEST_ROOT=/tmp/wawona-waypipe-guest-root

# 4) Preconditions
scripts/macos-container-firefox-wayland.sh --check

# 5) Run (first boot apt-installs firefox-esr into debian:bookworm-slim)
scripts/macos-container-firefox-wayland.sh
```

Do **not** use stock Apple `container run` for this smoke: it lacks
`--wayland-vsock-port` / `--waypipe-guest-*`. This script always calls
`wwn-containerd`.

## PASS

- Script leaves `--check` green.
- Guest boots; apt may run once; then Firefox starts with `MOZ_ENABLE_WAYLAND=1`.
- A Firefox toplevel appears on **Wawona Present** (compositor surface), not
  as a separate Cocoa X11 window.
- Logs show waypipe vsock attach; no hard fail on missing guest-root.

## Cleanup

```bash
scripts/macos-container-firefox-wayland.sh --cleanup
# or: pkill -f 'wwn-containerd.*wawona-firefox-'
```

One-shot `wwn-containerd run` exits when Firefox exits. No persistent VM to
delete beyond the process.

## Image note

`wawona-container-desktop:latest` is the prebaked flower/sway/hyprland image
and does **not** ship Firefox. Default image here is
`docker.io/library/debian:bookworm-slim` with `apt install firefox-esr`
(deb, not snap; snap cannot see the waypipe socket). Override with
`WAWONA_CONTAINER_IMAGE` only if that image already has a Wayland Firefox.

Machines card `machine-firefox` (Relay `container_ref=firefox`) is a different
product path. This script is the Apple Containerization CLI dogfood.

## Blockers / alternatives

| Blocker | What to do |
|---|---|
| No `waypipe-guest-root` | `nix build …#waypipe-guest-root` (see above). Without it, Wayland into Wawona cannot attach. |
| No `wwn-containerd` | Build/bundle from `wwn-containers`; stock Apple CLI is not enough. |
| No wayland-0 | Start tip Wawona first. |
| Apiserver down | `container system start`. |
| Want catalog Firefox without guest-root | **Labeled alt:** Colima + waypipe SSH (`firefox_wayland` in `xtask/src/appium/host.rs`). Not the product Apple Containerization path. |

Never document UTM/QEMU Spice as the display path for this smoke.
