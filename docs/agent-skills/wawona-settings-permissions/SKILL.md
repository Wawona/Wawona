---
name: wawona-settings-permissions
description: >
  Global Settings Permissions / host lifecycle chrome (menubar, updates,
  open-at-login, launch agents, privacy). Load before editing Permissions
  Settings, LaunchAgentManager, or Exact permissions rows.
---

# Settings Permissions (host lifecycle)

## Load first

1. Rule `wawona-settings-permissions` +
   `docs/agent-rules/wawona-settings-permissions.md`
2. `wawona-global-settings-exclusive` (in-app only; no PrefPane)
3. `wawona-platform-targets` / `wawona-mode-a-b` / `wawona-macos-no-appstore`
4. `wawona-exact-contract` when touching Exact Permissions section
5. RAG: `wwn-mcp` `host-lifecycle-permissions.md`

## Do

- One Permissions section gated by `host_lifecycle` + `settings_catalog`
- Real macOS hooks via `WWNLaunchAgentManager` (fail closed elsewhere)
- Check Now opens GitHub latest; no silent self-replace
- Privacy = system / browser deep links only

## Hard rejects

- PrefPane revival
- Fake Launch Agents success on iOS / web
- Menubar row on Android / Apple mobile
- In-app updater on Apple-mobile Mode A
- Mode B copy in store IPA
