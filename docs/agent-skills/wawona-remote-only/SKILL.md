---
name: wawona-remote-only
description: Wawona remote-only product law. Pairing helper + SSH/waypipe. No on-device VM/wasm/container/shell/ports.
---

# Remote only

Rule: `wawona-remote-only` (alwaysApply). Machines: `wawona-machine-types`.
Canonical: `docs/agent-rules/wawona-remote-only.md`.

## Pitch

1. Pair a Linux computer (optional **helper** syncs desktop Linux → Wawona).
2. Present Wayland universally on the compositor host.
3. Advanced: SSH + waypipe without the helper.

## Hard rejects

- On-device VM / container / Wasm Machines
- Shell / terminal / ports as the product path
- Assuming the face device can run guests
