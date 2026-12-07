# Guests are external (host-Wayland pivot)

Wawona does not ship a VM/container/wasm engine. Profiles launch Wayland
apps through **Apple Container**, **UTM**, **Colima**, or an existing
bridge socket. See `wawona-host-wayland` and `wawona-machine-types`.

## Hard rejects

- On-device Relay VM / wasm Machines
- waypipe-rs as required transport
- Bundled shell/terminal as north-star machine
