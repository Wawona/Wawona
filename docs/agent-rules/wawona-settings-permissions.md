# Settings → Permissions (host lifecycle chrome)

Authority for Global Settings **Permissions**: privacy deep links, Open at
Login, menubar/tray, Launch Agents / background services, and Check for
Updates. Product chrome stays in-app (`wawona-global-settings-exclusive`).
Never PrefPane. Never Mode B / jailbreak copy in store IPA.

Rust policy: `src/domain/host_lifecycle.rs` + `settings_catalog::Permissions`.
Gates also answer through `capabilities::gate` / UniFFI `capability_gate` /
`host_lifecycle_gate`.

Skill: `wawona-settings-permissions`. Cursor rule:
`wawona-settings-permissions`.

## Surfaces (one Permissions section)

| Row | Pref / control | Meaning |
|-----|----------------|---------|
| Privacy (Screen / Accessibility / Mic / Camera) | System deep link / Settings URL | Host grants only. Wawona does not store toggles. |
| Open at Login | `OpenAtLoginEnabled` + LaunchAgent / XDG | Desktop Login Item / autostart. |
| Menubar / Tray | `MenubarTrayEnabled` + agent | NSStatusItem / AppIndicator / NotifyIcon. |
| Launch Agents / services | Install / start / stop | launchd, systemd --user, Windows Task Scheduler (planned). |
| Check for Updates | `CheckForUpdatesEnabled` + Check Now | GitHub latest (manual download). Play on Android. |

## Platform matrix

Four states: **available** | **planned** | **blocked** | **forbidden**.

| Feature | macOS | Windows | Linux | iOS/iPadOS | Android | Web | tvOS | watchOS | visionOS |
|---------|-------|---------|-------|------------|---------|-----|------|---------|----------|
| Menubar / tray | available | available | available | forbidden | forbidden | forbidden | forbidden | forbidden | forbidden |
| App updates (in-app Check Now) | available | available | available | forbidden | available | planned | forbidden | forbidden | forbidden |
| Open at login | available | available | available | forbidden | planned | blocked | forbidden | forbidden | forbidden |
| Background services | available | planned | available | forbidden | planned | blocked | forbidden | forbidden | forbidden |
| Host permissions (privacy UI) | available | planned | planned | available | available | available | planned | planned | available |
| Permissions catalog section | yes | yes | yes | yes | yes | yes | no | no | yes |

Notes:

- **macOS** never App Store feature-gated (`wawona-macos-no-appstore`).
  LaunchAgents + menubar are real (`WWNLaunchAgentManager`, `--menubar`).
- **Apple-mobile Mode A**: App Store / TestFlight updates only. No launchd,
  no menubar, no Sparkle. Privacy deep link to app Settings URL only.
- **Android**: notification shade ≠ menubar (forbidden). Runtime permissions
  available. BootReceiver / FGS open-at-login planned.
- **Web**: browser Permission API available. Open-at-login blocked (OS PWA
  hooks only). No launchd.
- **Linux**: systemd `--user` + tray already under GTK Launch Agent page;
  catalog Permissions is the shared section id.
- **tvOS / watchOS**: omit Permissions from `visible_sections` (narrow
  catalog).

## Shipped vs planned

| Host | Shipped | Planned / fail-closed |
|------|---------|------------------------|
| macOS | Privacy deep links, Launch Agents install, Open at Login enable/disable, Menubar start/stop, Check Now → GitHub | Sparkle auto-replace (not wanted; keep manual download) |
| Linux | systemd user units + tray (GTK Launch Agent) | Fold UI copy under Permissions label; portal privacy rows |
| Android | Catalog + Check for Updates row (Exact / Compose) | BootReceiver open-at-login; Play in-app update API |
| Windows | Catalog + gates (Exact) | NotifyIcon, Startup / Task Scheduler, WinGet |
| iOS / iPadOS / visionOS | Privacy Settings URL | n/a (store update path) |
| Web | Privacy notice + Permission API story | PWA update channel |
| tvOS / watchOS | Section omitted | Limited prompts if OS adds them |

## Hard rejects

- PrefPane / Settings.bundle host for Permissions
- Dead Check for Updates toggle with no Check Now / download path
- Fake success for Launch Agents on iOS / web
- Menubar Settings row on Android / Apple mobile
- Mode B / jailbreak / ElleKit strings in store IPA
- Permissions catalog on watchOS / tvOS (keep narrow)

## Where to edit

| Change | Path |
|--------|------|
| Gate matrix | `src/domain/host_lifecycle.rs` |
| Catalog section | `src/domain/mod.rs` `settings_catalog` |
| Pref keys | `src/domain/prefs_keys.rs` |
| Swift catalog | `Sources/WawonaUIContracts/SettingsContracts.swift` |
| macOS host hooks | `PreferencesSectionsBuilder+Sections.permissionsItems`, `LaunchAgentManager` |
| Privacy UI | `Sources/WawonaUI/Settings/WWNPermissionsSettingsView.swift` |
| Exact chrome | sibling `exact/apps/wawona/app.contract` (Permissions section) |
| Capability mirror | `PlatformCapabilities` menubar/openAtLogin/updates gates |

## Verify

```bash
# Domain gates (needs nix/direnv pkg-config for full crate)
cargo test --lib host_lifecycle

# Exact Contract
cd ../exact && bun scripts/exact.mjs contract build apps/wawona/app.contract --json --errors-only

# macOS dogfood: Settings → Permissions → Install Launch Agents, Open at Login,
# Start Menubar, Check Now (opens GitHub). Privacy rows open System Settings.
```
