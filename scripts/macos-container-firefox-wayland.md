# macOS Apple Container Firefox (Wayland)

Operator smoke: run Firefox as a Linux Wayland client inside an Apple
Containerization VM (`wwn-containerd`) and present it on Wawona via waypipe
vsock into iland. Same pattern as `docs/testing/commands.md` (OCI + waypipe)
and `scripts/macos-container-gui-smoke.sh`.

## Why provision first

`wwn-containerd` attaches host waypipe as soon as the guest waypipe server
starts (`--oneshot`). If the guest is still mid `apt install firefox-esr`,
the host client can exit (HUP) before any Wayland env / title / ready marker.

Also: short tags like `wawona-firefox-esr:bookworm` fail `-i` (`invalid
domain`), and `docker.io/library/...` tries a hub pull. Local runs use an
OCI layout via `--image-archive`.

So this script:

1. Builds or reuses Apple-store image `wawona-firefox-esr:bookworm` (**no
   waypipe**), then saves `/tmp/wawona-firefox-esr-oci/layout`.
2. Starts the waypipe client path only with that layout (firefox already
   present).
3. Execs the real `firefox-esr` ELF (not `/usr/bin/firefox` stub) and leaves
   `WAYLAND_DISPLAY` unset when `WAYLAND_SOCKET` is set.

First boot budget defaults to 1200s (`WAWONA_FIREFOX_APT_BUDGET_SEC`).

## How to run

```bash
# 1) Wawona tip / LaunchAgent thin host (wayland-0)
# socket: /tmp/wawona-$UID/wayland-0

# 2) Apple container apiserver + kernel
container system start

# 3) Guest waypipe tree
nix build .#waypipe-guest-root -o /tmp/wawona-waypipe-guest-root
export WAWONA_WAYPIPE_GUEST_ROOT=/tmp/wawona-waypipe-guest-root

# 4) Preconditions
scripts/macos-container-firefox-wayland.sh --check

# 5a) Optional: provision only (apt + OCI layout, no waypipe)
scripts/macos-container-firefox-wayland.sh --provision

# 5b) Run (auto-provisions once if layout missing, then waypipe)
scripts/macos-container-firefox-wayland.sh
```

## PASS

- `--check` green; logs show `reusing OCI layout` or a completed provision.
- Guest prints `FIREFOX_BINARY_READY` (path under `/usr/lib/firefox-esr/`)
  then `wayland env WAYLAND_SOCKET=...` (DISPLAY unset when socket set).
- Firefox toplevel on **Wawona Present**; no `Failed to connect to Wayland
  display '/run/user/0/wayland-0'`.

## Cleanup

```bash
scripts/macos-container-firefox-wayland.sh --cleanup
```

Provisioned image + OCI layout stay for reuse.

## Blockers

| Blocker | What to do |
|---|---|
| Mid-apt waypipe HUP | `--provision` first; do not apt inside the waypipe session |
| `invalid domain` on `-i` | Use default OCI layout path (do not force short tag as `-i`) |
| `/usr/bin/firefox` stub | Script prefers `/usr/lib/firefox-esr/firefox-esr` |
| No wayland-0 | Start tip / thin host first |
