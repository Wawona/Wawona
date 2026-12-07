# Wawona Usage Guide

> Host-Wayland pivot. One job: Wayland on a foreign host. ExactUI launches
> apps. Own bridge for guests. Canonical: `docs/agent-rules/wawona-host-wayland.md`,
> `docs/agent-rules/wawona-remote-only.md`.

---

## Product (current)

| In scope | Out of scope |
|---|---|
| Smithay compositor + ExactUI chrome | Relay VM / wasm Runtime as product |
| Rootless macOS windows (IOSurface) | Bundled shell/terminal as north-star machine |
| External guests: Apple Container, UTM, Colima | waypipe-rs as required transport |
| `wawona-bridge` + guest agent | In-app patched ssh / fastfetch / weston ports |

Machines profiles launch Wayland apps through **external** runtimes or an
existing bridge socket. Do not assume Native Shell | VM | Container as the
current product picker. See `platforms.json` and `wawona-machine-types` for
Exact chrome kinds while migration continues.

---

## macOS tip (nix-less)

```bash
cargo xtask setup-sdk   # Apple mobile SDK seed when needed
cargo xtask ui          # Exact Contract chrome loop
cargo xtask run macos   # product tip when Exact + backend wired
cargo xtask proof mac-rootless
cargo xtask bench mac-present
```

Freshness proof must show an increasing frame counter. Screenshot-only green
is rejected.

---

## Bridge (guest ↔ host)

```bash
make host                 # bridge + xtask
./scripts/wawona-bridge/start-host.sh
./scripts/wawona-bridge/start-guest.sh   # inside guest / container
cargo xtask gate bridge
```

Transport is `crates/wawona-bridge`, not waypipe wire. Advanced SSH remoting
may still appear in historical docs; do not treat Settings → Waypipe as the
product north star.

---

## Linux

Prefer `cargo xtask` product paths when available. Legacy `nix run .#wawona`
may still exist while flakes remain for CI slices. Product authority is cargo
xtask (`wawona-nix-free` / `cargo xtask verify nixfree`).

---

## iOS device IPA (Rust host)

```bash
cargo xtask setup-sdk
unset SDKROOT
# Needs slim .deps/iphoneos (wayland, xkbcommon, pixman, epoll-shim):
cargo xtask ios-dev
```

Do not use sim archives for device link. Do not publish retired fat GHCR
iphoneos slices. Rule: `docs/agent-rules/wawona-ios-rust-host.md`.

---

## Report a bug

Copy logs from Settings (or tip console) and file a GitHub issue. Steps:
[`reporting-bugs.md`](reporting-bugs.md).
