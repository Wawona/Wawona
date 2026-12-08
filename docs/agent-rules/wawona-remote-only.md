# Guests are external (host-Wayland pivot)

Wawona is a **compositor host**. Primary UX: ExactUI launches Wayland apps;
guests attach through **external** runtimes or `wawona-bridge`. Canonical:
`wawona-host-wayland`, `wawona-product-map`, `wawona-machine-types`.

## Product

| In scope | Out of scope |
|---|---|
| Smithay compositor on foreign hosts | On-device Relay VM / wasm Runtime |
| ExactUI machine profile GUI | Bundled shell/terminal/fastfetch as product |
| External guests: Apple Container, UTM, Colima | waypipe-rs as required transport |
| Wawona CLI (machine control, supported hosts) | In-app shell utility toolbox |
| Own bridge (`wawona-bridge` + guest agent) | In-app patched ssh / weston ports |

Advanced remoting may still speak SSH for power users. Product transport is
the own bridge, not a Settings → Waypipe north star.

## Hard rejects

- On-device Relay VM / container / Wasm as Machines product
- waypipe-rs as required transport
- Bundled shell/terminal/fastfetch as product keep-set
- New in-app software ports as the way to run apps
- Assuming the face device can run guests without an external runtime
