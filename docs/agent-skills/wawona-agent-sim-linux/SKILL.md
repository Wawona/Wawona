---
name: wawona-agent-sim-linux
description: Drive Wawona iOS Simulator UX from a Linux agent host via Developing-Gamer/agent-sim. Use when not on macOS for iOS sim dogfood. Not Appium Gate, not vphone Mode B.
---

# agent-sim on Linux

Upstream: https://github.com/Developing-Gamer/agent-sim

Canonical rule: `wawona-agent-sim-linux` /
`docs/agent-rules/wawona-agent-sim-linux.md`.

## When

Agent or laptop is **Linux**. Need iOS Simulator install / AX snapshot / tap.
macOS hosts stay on **agent-device**. GitHub Mode A UI stays **Appium**.

## Minimal loop

```sh
# once on the Linux box
curl -fsSL https://raw.githubusercontent.com/Developing-Gamer/agent-sim/main/install.sh | bash
agent-sim setup && agent-sim up

# after a Darwin/CI tip artifact lands on this host
agent-sim install path/to/Wawona.app
agent-sim launch com.aspauldingcode.Wawona
agent-sim snapshot
agent-sim tap @eN
```

MCP: `{ "command": "agent-sim", "args": ["mcp"] }`.

## Hard rejects

- Replace Appium Gate with agent-sim
- Use for Mode B tipa / IOMFB (vphone)
- FairPlay App Store IPAs
- Assume Exact iOS tip compiles on Linux without a proven builder
