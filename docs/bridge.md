# Wawona bridge protocol

Guest Linux apps talk Wayland to `wawona-guest-agent`. The agent forwards
control messages and buffer bytes to the host over:

1. **Control socket** (Unix / publish-socket / vsock): JSON lines, see
   `crates/wawona-bridge/src/protocol.rs`.
2. **Shared pool file** (default 256 MiB): ARGB pixels or Vulkan staging.

Not waypipe. Not Relay.

## Runtimes

Exact profiles select: `apple-container` | `utm` | `colima` | `ssh-socket` |
`local`.

## Remoted Vulkan

`crates/wawona-bridge/src/remoted_vk.rs` defines the ICD remote ABI. Host ICD
is forced: KosmicKrisp on OS 26+, MoltenVK below. GL clients use Zink onto
that Vulkan path.
