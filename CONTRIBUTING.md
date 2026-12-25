# Contributing to Wawona

## Wawona's North Star

All work follows [NORTH_STAR](NORTH_STAR.md) and the [ALL_TARGETS platform scope](platforms.json). Include target-specific evidence or explicit blockers, and run `cargo xtask verify north-star`. A green policy check is not a runtime or release certification.

## Wayland protocols

Protocol work follows the **Wayland Protocol Compatibility Policy**:

> Prefer the newest stable version of a Wayland protocol, and rely on Wayland
> version negotiation for backward compatibility. Implement older protocol
> revisions separately only when they have a distinct interface name or are
> required for real-world client compatibility. Avoid maintaining duplicate
> implementations of the same interface revision solely for legacy clients.

Full policy, guidelines, and the **protocol PR checklist**:
[`docs/PROTOCOLS.md`](./docs/PROTOCOLS.md).

Agent / Cursor mirror: `docs/agent-rules/wawona-wayland-protocol-compat.md`
(rule id `wawona-wayland-protocol-compat`).

Before opening a protocol PR, run through that checklist and keep
`docs/protocol-status.md` in sync
(`cargo xtask gen protocol-status`, which also syncs
https://wawona.io/docs/contributor/protocols/ when `../wawona.io` is
checked out). Attach protocol issues to titles in
[`docs/protocol-milestones.md`](./docs/protocol-milestones.md).

## Agents and IDE rules

AI agents should load `AGENTS.md` and the rules under `docs/agent-rules/` /
workspace `.cursor/rules/`. For Wayland, Smithay, and platform facts, prefer
**wwn-mcp** over training priors (see `AGENTS.md`).
