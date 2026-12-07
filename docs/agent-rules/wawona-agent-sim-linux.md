# Linux host: iOS Simulator for AI agents (agent-sim)

When the developer or agent host is **not macOS**, Wawona iOS UI work can
still run against an iOS Simulator via
[Developing-Gamer/agent-sim](https://github.com/Developing-Gamer/agent-sim):
Apple's simulator runtime on an x86-64 Linux VM, CLI + MCP for install,
snapshot, tap, type, scroll, and a live browser view.

This is a **host-side** path for agents on Linux. It does not replace Darwin
for building Exact Apple tips when the builder must be macOS + Xcode 27.

## When to use it

| Situation | Tool |
|---|---|
| Agent / CI / laptop is **Linux** and needs iOS Simulator control | **agent-sim** |
| Agent host is **macOS** (local dogfood, vphone Mode B) | **agent-device** |
| Mode A UI on **GitHub runners** | **Appium** (`wawona-appium-ui-gh`) |

Do not conflate agent-sim with vphone Mode B (`wawona-vphone-control`) or with
building `.deps` / Exact IPA on Linux.

## Setup (upstream)

x86-64 Linux, Ubuntu 24.04 class (8+ CPUs, 16 GB RAM, ~60 GB free):

```sh
curl -fsSL https://raw.githubusercontent.com/Developing-Gamer/agent-sim/main/install.sh | bash
agent-sim setup      # once: x86Sim + Apple iOS runtime + first phone
agent-sim up
agent-sim snapshot
```

MCP (Cursor / Claude Code / Codex):

```json
{ "mcpServers": { "agent-sim": { "command": "agent-sim", "args": ["mcp"] } } }
```

Upstream status is **early**. Read their `docs/KNOWN_ISSUES.md` before
treating a red cell as a Wawona product bug.

## Wawona loop on Linux

1. Produce a **simulator** installable (simulator `.app`, or a
   non-FairPlay device IPA that agent-sim can convert). Prefer an artifact
   from a Darwin Exact tip / CI (`cargo xtask tip ios` / archive) copied to
   the Linux host. Do not claim a full Exact iOS tip compile on Linux unless
   that builder path exists and is green.
2. Install and drive:

```sh
agent-sim install path/to/Wawona.app   # or .ipa
agent-sim launch com.aspauldingcode.Wawona
agent-sim snapshot
agent-sim tap @eN
```

Bundle id stays Exact product `com.aspauldingcode.Wawona` (store / tip).

3. Record evidence (screenshots, snapshot text) the same way as agent-device
   dogfood: prove Machines / Settings / Present on the guest, not host
   screencapture of the Linux desktop.

## Hard rejects

- Treating agent-sim as a substitute for Appium Gate UI on GitHub runners
- Treating agent-sim as Mode B / TrollStore / IOMFB proof (use vphone)
- Assuming Linux can replace Xcode 27 for every Exact Apple compile step
- Shipping FairPlay App Store IPAs into agent-sim (upstream: Ad Hoc /
  Development / Enterprise or simulator builds only)

## Related

- Local macOS / vphone: `wawona-agent-device`, skill `wawona-ios-sim-runtime`
- GH Mode A UI: `wawona-appium-ui-gh`
- Tip stamps: `wawona-test-tip-app`
- Upstream: https://github.com/Developing-Gamer/agent-sim
