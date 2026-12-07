---
name: wawona-remote-only
description: Wawona host-Wayland / remote product law. External guests + own bridge. No on-device VM/wasm/container/shell/ports as product.
---

# Remote / host Wayland

Rule: `wawona-remote-only` (alwaysApply). Machines: `wawona-machine-types`.
Canonical: `docs/agent-rules/wawona-remote-only.md`,
`docs/agent-rules/wawona-host-wayland.md`.

## Pitch

1. ExactUI launches Wayland app profiles.
2. Guests: Apple Container / UTM / Colima / bridge socket.
3. Transport: `wawona-bridge` (+ guest agent). Not waypipe-rs required.

## Hard rejects

- On-device Relay VM / container / Wasm Machines
- Shell / terminal / ports as the product path
- Assuming the face device can run guests without an external runtime
