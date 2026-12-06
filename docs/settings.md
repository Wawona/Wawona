# Wawona Settings Reference

> Settings for macOS, iOS family, Android, and Linux. Public subset for
> wawona.io: this file. Do not scrape App Review notes onto the site.

---

## Canonical Settings Architecture

- Canonical machine profile store key: `wawona.machineProfiles.v1` (JSON data payload).
- Canonical active machine key: `wawona.activeMachineId.v1`.
- Canonical global preferences namespace: `wawona.pref.*`.
- Machine resolution precedence is **machine overrides > global defaults > hardcoded defaults**.
- Effective runtime settings must be derived from `resolvedSettings(for:)` semantics.
- Apple keeps a canonical global transport snapshot in
  `wawona.globalSettingsSnapshot.v1`. Applying one machine may stage legacy
  runtime keys in `NSUserDefaults`, but those staged values must never become
  the defaults inherited by the next machine.
- Diagnostics are persisted as typed entries with category + mode (`configLint` or `runtimeProbe`).

## Global Settings exclusivity (one place per platform)

Hard rule: `docs/agent-rules/wawona-global-settings-exclusive.md`. Exactly
**one** Global Settings host per target. That host is **inside the Wawona app**.
Never PrefPane, Settings.bundle, Settings-Watch.bundle, or App Info Preferences.

| Target / band | Sole Global Settings host |
|---|---|
| **macOS** | In-app `WWNGlobalSettingsHostView` replaces Machines chrome in the main window (gear / Cmd-,). Never a sheet |
| **iOS / iPadOS** | In-app `WWNGlobalSettingsHostView` (gear; not Machines home sidebar) |
| **watchOS prefs** | In-app `WatchGlobalSettingsView` on the wrist |
| **tvOS / visionOS** | In-app `WWNGlobalSettingsHostView` |
| **Android** | In-app Compose `SettingsDialog` |
| **Linux** | In-app libadwaita settings dialog |

Schema authority: Rust `settings_catalog` + Swift `GlobalSettingsCatalog` +
`wawona.pref.*`. Storage is the app container (`UserDefaults.standard` /
SharedPreferences). Reject invented keys (`wawona_sync_interval`, …) and
`group.com.wawona.global`. Never a PrefPane suite.

Not a second Global Settings hub: Machines editors; one-shot actions (Watch
send, import, log copy). Desktop / About / Dependencies stay in the same
in-app catalog via `visibleSections`.

## UI surfaces (Apple / Android)

| Layer | UI | Entry points |
|-------|-----|--------------|
| **Global Wawona Settings** | **One in-app host per platform** (table above). Catalog from `GlobalSettingsCatalog` / Rust `settings_catalog`. Apple: `WWNGlobalSettingsHostView` replaces Machines chrome in the main window (section sidebar + `WWNSettingsSectionView`). Never a floating sheet on macOS. iOS text/password use push editors. Android: Compose `SettingsDialog`. Linux: libadwaita dialog | macOS Cmd-, / menubar / toolbar Settings. iOS toolbar gear. Watch sheet from Machines. Android in-app gear. Never System Settings or Settings.app |
| **Machine profiles + overrides** | SwiftUI (`MachineEditorView` via `MachineEditorValidation`, `MachineSettingsView`) | Add / swipe **Edit** = identity editor; **Machine Settings** = per-machine overrides |

Global Settings sections come from Rust `settings_catalog` /
`GlobalSettingsCatalog.visibleSections` (`SettingsContracts.swift`). Store
hosts share: Display, Input, Graphics, Env Vars, Waypipe, SSH, About,
Dependencies. Every Apple host adds iCloud Sync. iOS adds Apple Watch (and
Desktop only in Mode B). Desktop hosts and phone/tablet Android / Web /
iOS/visionOS add **Permissions** (privacy, Open at Login, Updates, tray).
tvOS and watchOS omit Permissions.
There is **no Advanced** sidebar row: nested compositors / Display Backend /
Multiple Clients live under Display; shake / swipe under Input; session
thumbnails under Graphics. watchOS omits Desktop. Watch globals edit on the
wrist. Same `wawona.pref.*` keys.

### Settings row layout

A Settings row is two columns. Never put a paragraph in both.

- **Switch:** one-line title (truncate if needed) | On/Off. No helper copy in the row.
- **Multi-option (iOS family):** one-line title | current value and a
  disclosure chevron. Tap pushes a full list page (checkmark on the
  selected row). iPhone, iPad, Apple TV, and Vision Pro.
- **Multi-option (macOS):** one-line title | `NSPopUpButton` switcher in
  the trailing column. Native Cocoa menu. No chevron and no second page.
- **Info:** one-line title plus the current value. Short values sit on the
  trailing edge. Longer copy wraps in the row. Never a placeholder
  ellipsis. Tap opens a sheet with the full value and description.
- Short text values (1024, Set) may sit in the trailing column on one line.

---

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **Color Operations / HDR** | `colorOperations` / `ColorOperations` | Switch | On | All | Allow HDR when clients negotiate `wp_color_management` / HDR buffers. Does not force Metal EDR for SDR |
| **Force Server-Side Decorations** | `forceServerSideDecorations` / `ForceServerSideDecorations` | Switch | Off | macOS, Windows | When off, clients may draw CSD (windowless custom chrome). Every other `ALL_TARGETS` host always uses SSD (no Settings row) |
| **Respect Safe Area** | `respectSafeArea` / `RespectSafeArea` | Switch | On | iPhone / iPad | Avoid notches, Dynamic Island, display cutouts |
| **Show macOS Cursor** | `RenderMacOSPointer` | Switch | Off | macOS only | Toggle visibility of the macOS system cursor |

Auto Scale (`AutoScale`) and DMABUF (`DmabufEnabled`) stay on internally. They have no Settings row. Nested Weston Backend (`NestedWestonBackend`) is not a Settings picker; Display Backend (`CompositorBackend`) is the launch path.

---

## Apple Watch

Watch **Global Settings** live in the wrist app (`WatchGlobalSettingsView`).
iPhone **Apple Watch** catalog section is companion document transfer only
(WatchConnectivity send-side), not a second Watch prefs host.

Companion documents for the paired Watch ([#151](https://github.com/Wawona/Wawona/issues/151)).
Transport is **WatchConnectivity** (`WCSession.transferFile`). Not SFTP on the
Watch; not iCloud Drive ubiquity on watchOS. AX id: `wwn.settings.appleWatch`.

| Setting | Key / control | Type | Platforms | Description |
|---------|---------------|------|-----------|-------------|
| **Companion Status** | (info) | Info | iOS | Paired / Watch app installed / reachable |
| **Last Transfer** | `wawona.pref.watchCompanionLast*` | Info | iOS | Last queued/failed send |
| **Send Document to Watch** | document picker (one or more files) → staged outbox → `transferFile` | Button | iOS | Queue files (including `.wasm`) into Watch `Documents/Wawona/inbox` |

CloudKit catalog mirror is tracked as a follow-up ([#155](https://github.com/Wawona/Wawona/issues/155)).
watchOS runs the same Relay Pulley interpreter as iOS ([`wawona-relay-wasm`](agent-rules/wawona-relay-wasm.md)). Transfer via WatchConnectivity still lands in `Documents/Wawona/inbox`.

---

## Graphics

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **Vulkan Driver** | `vulkanDriver` / `VulkanDriver` | Dropdown | KosmicKrisp on Apple Silicon + macOS 26+; else MoltenVK on Apple; `system` on Android and Linux | GPU targets | Android and Linux: None, System, or SwiftShader. KosmicKrisp and MoltenVK are Metal-only translation layers for Apple and forbidden on Linux and Android. No Turnip, no `/dev/kgsl`. Apple: None, MoltenVK, KosmicKrisp. watchOS GL/VK is blocked (no Metal). Watch present is SpriteKit. |
| **OpenGL Driver** | `openglDriver` / `OpenGLDriver` | Dropdown | `system` (Android, Linux), `angle` (macOS/iOS/tvOS GPU) | GPU targets | Android and Linux: None, ANGLE, System. Apple GPU targets: None, ANGLE. No MoltenGL. tvOS GPU defaults to ANGLE (Phase 1 leftover `none` migrates once). watchOS: None. |

---

## Input

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **Touch Input Type** | `TouchInputType` / runtime `inputProfile` | Dropdown | Multi-Touch | iOS, iPadOS, visionOS, Android (global + per-machine); watchOS Multi-Touch only | Multi-Touch (`wl_touch`) or Touchpad (virtual pointer). watchOS is direct finger only. No virtual/trackpad cursor. Per-machine override lives in Machine Settings → Input only (not Add/Edit). Prefer Multi-Touch for Weston panel / terminals / nested clients. |
| **Pointer Emulation for Touch** | `TouchPointerEmulation` / `touchPointerEmulation` | Switch | Off | iOS, iPadOS, visionOS, Android, watchOS | Optional `wl_pointer` stream for clients that never bind `wl_touch`. Nested weston/niri chrome already gets `BTN_LEFT` from compositor seat policy. |
| **Show Virtual Cursor** | `RenderMacOSPointer` | Switch | Off | All except watchOS | Host overlay or real macOS pointer. **Non-compositor clients only.** Nested niri/weston and iland DRM compositors hide and grab the host pointer (including iOS Touchpad `_cursorLayer`) and draw `wl_pointer` themselves. The switch does not unhide that overlay. |
| **Nested Compositor Cursor** | `NestedCompositorCursor` | Dropdown | virtual | Leftover | Must not put a Wawona pointer on a compositor. Ignore for niri/weston. See `wawona-nested-compositor-cursor`. |
| **Touchpad Mode** | `touchpadMode` | Switch | Off | Android | Same as Touchpad on iOS |
| **Swap CMD with ALT** | `SwapCmdWithAlt` | Switch | On (macOS/iOS) | macOS, iOS | Swap Command and Alt keys |
| **Universal Clipboard** | `universalClipboard` / `UniversalClipboard` | Switch | On | All except tvOS pasteboard | Sync `wl_data_device` with the host pasteboard. Enables macOS Edit menu and hardware-keyboard Copy/Paste. Multi-Touch long-press stays `wl_touch` so the client toolkit can show handles and Copy. Does **not** draw OS selection handles on Wayland client text. tvOS has no `UIPasteboard`. |

---

## Connection (macOS / iOS)

Networking only. Wayland socket / shell environment variables live under
**Environment Variables** (not duplicated here).

| Setting | Key | Type | Description |
|---------|-----|------|-------------|
| **TCP Port** | `TCPListenerPort` | Number | Port for TCP listener (default 6000) |

---

## Environment Variables

Windows-style environment variable manager ([#157](https://github.com/Wawona/Wawona/issues/157)). **Single Settings section** inventories every var Wawona injects, with Edit / New / per-row Reset / Reset Wawona-managed / Reset all. Per-machine overrides are under **Edit Machine → Environment Variables**. First-class Settings (Vulkan, Display Backend, SSH) stay; the table is the override surface.

| Setting | Key | Type | Platforms | Description |
|---------|-----|------|-----------|-------------|
| **Environment Variables** | `wawona.pref.environment.v1` (global); `runtimeOverrides.environment` (per-machine) | Table | All | Name / value / source / Reset. Actions: New, Edit, Unset, Reset this, Reset Wawona-managed, Reset all |
| **Display Backend (per-machine)** | `runtimeOverrides.compositorBackend` | Popup | All | `auto` \| `wayland` \| `drm`; inherits global `CompositorBackend` when unset |

Precedence: **machine overrides > global overrides > first-class setting mapping > catalog default**. Catalog: `contracts/environment-catalog.yaml`. Secrets (`SSHPASS`, `WAYPIPE_SSH_PASSWORD`) are never shown. Apple-mobile spawn strips `DYLD_*` / `LD_*` even if user extras set them.

a11y: `wwn.settings.environment.*`

Local issue doc: [`docs/issues/environment-variables-gui.md`](issues/environment-variables-gui.md).

---

## Machines (global Settings, not the Machines window)

AX id: `wwn.settings.machines`.

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **Shake to Exit Machine** | `wawona.pref.shakeToCloseEnabled` | Switch | On | iOS, Android, watchOS, visionOS | Shake confirms closing the active machine session |
| **Menu / Shake to Exit Machine** | `wawona.pref.shakeToCloseEnabled` (same key) | Switch | On | tvOS | Menu/Back confirms session exit. Shake on the 1st-gen Siri Remote only (`GCMotion`). Play/Pause toggles keyboard. Clickpad moves the pointer |
| **Swipe Back to Exit Machine** | `wawona.pref.swipeBackToCloseEnabled` | Switch | On | iOS, Android, watchOS, visionOS | Edge swipe back asks before closing |
| **Session Thumbnails** | `MachineSessionThumbnailsEnabled` | Switch | On | All | Last session frame on machine cards |
| **Virtual Machine Engine** | (read-only) | Info | platform | macOS, iOS, Android, Linux | Selected by `wwn-vms`. Hidden on tvOS / watchOS / visionOS |
| **Virtual Machine VSock Port** | `MachineVMVsockPort` | Number | 1024 | macOS, iOS, Android, Linux | Guest waypipe vsock port |
| **Container Runtime** | (read-only) | Info | platform | macOS, iOS, Android, Linux | Selected by `wwn-containers`. Hidden on tvOS / watchOS / visionOS |
| **Container Image Store** | `MachineContainerImageStore` | Text | `~/.local/share/wawona/oci` | macOS, iOS, Android, Linux | OCI store for pulled images |

One Settings section. Session gestures and VM/container prefs share `wwn.settings.machines`. Not a second sidebar row.

---

## iCloud Sync (Apple)

AX id: `wwn.settings.icloudSync`. Shown on every Apple target (macOS, iOS,
iPadOS, visionOS, tvOS, watchOS). Omitted on Android and Linux.

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **iCloud Sync** | `wawona.pref.cloudKitSyncEnabled` | Switch | On | All Apple | CloudKit sync of machines, tags, pins, env vars, preferences, and HOME files. Passwords and key paths stay on the device |
| **Status / Last Synced / HOME Files** | (info) | Info | | All Apple | `accountStatus`, last pass time, synced HOME file count |
| **Sync Now** | (button) | Button | | All Apple | Runs one fetch + push pass |
| **iCloud Drive HOME** | `wawona.pref.localShellICloudSyncEnabled` | Switch | Off | macOS, iOS, iPadOS, visionOS | Separate: shell HOME in iCloud Drive ubiquity (`WWNRootfsICloudSync`) |

CloudKit transport: container `iCloud.com.aspauldingcode.Wawona`, private
database, custom zone `WawonaSync`. Records `WawonaDefault` (`key`, `value`,
`modified`) and `WawonaHomeFile` (`path`, `file` CKAsset, `modified`).
`CKDatabaseSubscription` `wawona-private-changes` plus app foreground, a
debounced local change, silent push, and the watchOS `wawona.cloudsync`
background refresh trigger a pass. Newer `modified` wins. A key never synced
on this device yields to the cloud copy. Machine profiles merge in Rust and
keep local secrets.

Rust `domain::cloud_sync` owns the synced key allowlist, HOME exclusions
(`.cache`, `.Trash`, `inbox`, `.local/state`, `.zsh_sessions`, `.DS_Store`,
`.zcompdump*`, `*.icloud`), caps (25 MiB per file, 2000 files), conflict
choice, and profile merge. Swift `WWNCloudSync` is transport only. Sync
fails closed (status, no `CKContainer`) when the binary lacks the CloudKit
entitlement, and needs iOS 15 / tvOS 15 / watchOS 8 / macOS 12.

Apple [QA1935](https://developer.apple.com/library/archive/qa/qa1935/_index.html):
iCloud Drive is unavailable on tvOS and watchOS (`ubiquityIdentityToken` is
always nil), so the Drive HOME switch is absent there (gate
`icloud_drive_home` blocked). CloudKit covers HOME files on those targets.

---

## Local Shell

Three actions only: **Reset Shell Dotfiles**, **Reset System Tree**, **Import
File to Home**. Platform / HOME / template info rows and Finder help are not
Settings fields. Hidden on tvOS / watchOS when those capabilities are absent.

---

## Display and About

| Setting | Key | Type | Default | Platforms | Description |
|---------|-----|------|---------|------------|-------------|
| **Display Backend** | `CompositorBackend` | Popup | `auto` | All | Nested compositor backend: `auto`, `wayland`, or `drm`. Resolved by `WWNResolveCompositorBackend` onto `NIRI_BACKEND` / `weston --backend=`. Do not pin nested-only. |
| **Text Assist** | `enableTextAssist` | Switch | Off | iOS, Android | Host text assist / autocorrect via the compositor text-input path. iOS still reads this key. |
| **Dictation** | `enableDictation` | Switch | Off | Android | Android dictation toggle (paired with Text Assist). |
| **Nested Compositors** | `nestedCompositorsSupport` / `NestedCompositorsSupport` | Switch | On | All | Nested Weston and Niri when installed (deb/wasm). Not mandatory in-app archives. |
| **Multiple Clients** | `multipleClients` / `MultipleClients` | Switch | On | All | Allow multiple Wayland clients simultaneously |
| **Log Level** | `wawona.pref.logLevel` | Popup | info | About, all | Minimum log severity for the in-app log ring |

---

## Waypipe

| Setting | Key | Type | Default | Description |
|---------|-----|------|---------|-------------|
| **Display Number** | `WaylandDisplayNumber` / `waypipeDisplay` | Number/Text | 0 | Display number (0 = wayland-0) |
| **Socket Path** | `waypipeSocket` | Text | (platform) | Unix socket path (Android: cache dir) |
| **Compression** | `WaypipeCompress` / `waypipeCompress` | Dropdown | lz4 | none, lz4, zstd |
| **Compression Level** | `WaypipeCompressLevel` / `waypipeCompressLevel` | Number | 7 | Zstd level (1-22) |
| **Threads** | `WaypipeThreads` / `waypipeThreads` | Number | 0 | 0 = auto |
| **Video Compression** | `WaypipeVideo` / `waypipeVideo` | Dropdown | none | none, h264, vp9, av1 |
| **Video Encoding** | `WaypipeVideoEncoding` / `waypipeVideoEncoding` | Dropdown | hw | hw, sw, hwenc, swenc |
| **Video Decoding** | `WaypipeVideoDecoding` / `waypipeVideoDecoding` | Dropdown | hw | hw, sw, hwdec, swdec |
| **Bits Per Frame** | `WaypipeVideoBpf` / `waypipeVideoBpf` | Number | (empty) | Target bit rate for video |
| **Use SSH Config** | `WaypipeUseSSHConfig` | Switch | On | Use SSH section for connection |
| **Remote Command** | `WaypipeRemoteCommand` / `waypipeRemoteCommand` | Text | (empty) | Command to run remotely (e.g. weston-terminal) |
| **Custom Script** | `waypipeCustomScript` | Multiline | (empty) | Full command line (overrides Remote Command) |
| **Debug Mode** | `WaypipeDebug` / `waypipeDebug` | Switch | Off | Verbose logging |
| **Disable GPU** | `WaypipeNoGpu` / `waypipeDisableGpu` | Switch | Off | Force Waypipe `--no-gpu` (SHM). Default off: dmabuf/GPU transport; clients keep GL/VK/ANGLE/llvmpipe |
| **One-shot** | `WaypipeOneshot` / `waypipeOneshot` | Switch | Off | Exit when client disconnects |
| **Unlink Socket** | `WaypipeUnlinkSocket` / `waypipeUnlinkOnExit` | Switch | Off (macOS/iOS), On (Android) | Remove socket on exit |
| **Login Shell** | `WaypipeLoginShell` / `waypipeLoginShell` | Switch | Off | Run in login shell on remote |
| **Title Prefix** | `WaypipeTitlePrefix` / `waypipeTitlePrefix` | Text | (empty) | Prefix for window titles (e.g. "Remote:") |
| **Security Context** | `WaypipeSecCtx` / `waypipeSecCtx` | Text | (empty) | SELinux context (Linux only) |

---

## SSH

| Setting | Key | Type | Default | Description |
|---------|-----|------|---------|-------------|
| **SSH Host** | `SSHHost` / `waypipeSSHHost` | Text | (empty) | Remote host IP or hostname |
| **SSH User** | `SSHUser` / `waypipeSSHUser` | Text | (empty) | SSH username |
| **SSH Port** | `SSHPort` / `waypipeSSHPort` | Text | 22 | SSH port (Test SSH + waypipe honor this) |
| **Auth Method** | `SSHAuthMethod` / `WaypipeSSHAuthMethod` / `sshAuthMethod` | Dropdown | password | Password or Public Key (namespaces stay synced) |
| **Password** | `SSHPassword` / `waypipeSSHPassword` | Password | (empty) | SSH password (when Auth = Password) |
| **Key Type** | `SSHKeyType` / `sshKeyType` | Dropdown | ed25519 | Algorithm for Generate Key (`ed25519` / `ecdsa` / `rsa`) |
| **Generate Key** | (action) | Button | - | Invokes platform `ssh-keygen`; writes Documents/ssh (Apple) or filesDir/ssh (Android); sets `SSHKeyPath` **and** `WaypipeSSHKeyPath`; dual-syncs Machine apply |
| **Import GPG SSH Key** | (action) | Button | - | Pair a GPG Authentication key exported as OpenSSH via `gpg --export-ssh-key` (or any OpenSSH/PEM private key). macOS may also use gpg-agent as `ssh-agent`. |
| **Key Path** | `SSHKeyPath` / `WaypipeSSHKeyPath` / `sshKeyPath` | Text | ~/.ssh/id_ed25519 (macOS) | Path to private key (dual-namespace sync) |
| **Key Passphrase** | `SSHKeyPassphrase` / `WaypipeSSHKeyPassphrase` / `sshKeyPassphrase` | Password | (empty) | Passphrase for encrypted key (used by Generate Key `-N` and auth) |
| **Enable SSH** | `waypipeSSHEnabled` | Switch | On | Use SSH transport for Waypipe |

**Hard requirement:** every Apple target (incl. watchOS/tvOS/visionOS) and Android can generate **ed25519 / ecdsa / rsa** from Settings GUI **and** from the in-app PTY (`ssh-keygen` via wwn-zsh → `ssh_keygen_main` / OpenSSH). Empty passphrase → OpenSSH `openssh-key-v1` (GPG-export compatible). Non-empty → encrypted private key (Apple: PKCS#8; Android/macOS OpenSSH: native). Public key auth syncs across Machines via `applyMachineToRuntimePrefs` (`SSH*` ↔ `WaypipeSSH*`).

Apple mobile terminal/Settings keygen uses **libssh2 CLI** (`libwwn-ssh-cli.a`). Android uses **OpenSSH portable** jniLibs. Never OpenSSH-inprocess on Apple mobile. GnuPG itself is not bundled on mobile. Pair with `gpg --export-ssh-key` on a host that has GPG.

---

## Permissions (host lifecycle)

AX id: `wwn.settings.permissions`. Catalog from Rust `settings_catalog`
Permissions + `host_lifecycle` gates. Rule:
[`agent-rules/wawona-settings-permissions.md`](agent-rules/wawona-settings-permissions.md).

Shown on macOS, Linux, Windows, Android, Web, iOS/iPadOS/visionOS. Omitted on
tvOS and watchOS (narrow catalog).

| Setting | Key / control | Type | Platforms | Description |
|---------|---------------|------|-----------|-------------|
| **Screen / Accessibility / Mic / Camera** | System deep link / Settings URL | Button | Privacy hosts | Opens host privacy UI. Grants are not Wawona prefs. |
| **Open at Login** | `OpenAtLoginEnabled` + LaunchAgent / XDG | Button / switch | macOS, Linux, Windows | Login Item / autostart. Forbidden on Apple mobile and web (web = blocked). |
| **Menubar / Tray** | `MenubarTrayEnabled` + agent | Button / switch | macOS, Linux, Windows | Status item. Forbidden on Android (notification shade ≠ menubar) and Apple mobile. |
| **Install Launch Agents** | (action) | Button | macOS (Linux: systemd page) | Compositor host + menubar agents. |
| **Check for Updates** | `CheckForUpdatesEnabled` | Switch | macOS, Linux, Windows, Android, Web | Default on. Forbidden on Apple-mobile Mode A (store updates only). |
| **Check Now** | (action) | Button | same as Check for Updates | Opens GitHub latest release. Download stays manual. |

---

## Desktop Replacement (macOS + Android planned; TrollStore iOS Mode B toggle; App Store iOS forbidden)

Never ship Desktop/LockScreen UI on App Store Apple-mobile
targets, and never mention jailbreak in those binaries. Canonical behavior:
[`iland-mode-a-b-desktop.md`](./iland-mode-a-b-desktop.md). Wawona Swinging Bridge is separate:
[`swinging-bridge.md`](./swinging-bridge.md).

### iOS TrollStore Mode B (`NSUserDefaults`)

The Mode B tipa shows the same Machines and Settings UI as Mode A. IOMFB is
idle until Desktop Replacement is engaged.

| Setting | Key | Type | Default | Description |
|---------|-----|------|---------|-------------|
| Enable Desktop Replacement | `DesktopReplacementEnabled` | Switch | Off | Intent only. Does not take the panel. Off restores IOMFB and returns Machines |
| Replace now | (button) | Button | - | Take IOMFB now and open the wwn-igetty picker (Weston, Niri, VM, container, Wawona Console PTY) |
| Desktop Machine | `DesktopReplacementMachineId` | Popup | None | Native Shell Wayland compositor machines only (Weston / Niri). Not a free-text machine id |

### macOS (`NSUserDefaults`)

| Setting | Key | Type | Default | Description |
|---------|-----|------|---------|-------------|
| SIP status (info) | (runtime `WWNSipStatus`) | Info | - | Value is **Fully Disabled** only when `csrutil disable` took. Partial (`enable --without debug`) shows Partially Disabled and Mode B is refused |
| Enable Desktop Replacement | `DesktopReplacementEnabled` | Switch | Off | Mode B intent when SIP allows; refused/cleared if SIP blocks or Mode B dylib missing. Enable checks watchdog coverage, heals if stale, and installs sudoers NOPASSWD plus Path B. Does not take over the screen. **Replace now** disables IOWatchdog, then unloads watchdogd and WindowServer. Login and `--compositor-host` do not unload WindowServer. Restart keeps this switch on. |
| Desktop Machine | `DesktopReplacementMachineId` | Popup | None | Picker of Native Shell Wayland compositor machines (Weston / Niri). Terminal, Wasm, Waypipe, and SSH sessions are omitted |
| Enable Lockscreen Replacement | `LockscreenReplacementEnabled` | Switch | Off | Greeter / machine picker before Desktop |
| Lockscreen Machine | `LockscreenReplacementMachineId` | Popup | - | Native-port greeter machine |
| Wawona Swinging Bridge | `AnowaWEnabled` | Switch | Off | **Not** Desktop. See [`swinging-bridge.md`](./swinging-bridge.md) |

Mode B loads bundled `libwayland-mac.dylib` only from
`wawona-macos-desktop-host` builds. Store-safe `wawona-macos` stays Mode A.

### Android (`SharedPreferences`)

| Setting | Key | Description |
|---------|-----|-------------|
| Desktop enabled | `wawona.desktop.enabled` | Default Home App role (no root) |
| Desktop machine | `wawona.desktop.machineId` | Native-port profiles only |
| Lockscreen | `wawona.lockscreen.*` | Platform LockScreen APIs (no root) |
| App Bridge | `wawona.swingingBridge.enabled` | Wawona Swinging Bridge. Separate from Desktop/LockScreen |
| Wawona Swinging Bridge Mode B | `wawona.swingingBridge.powerMode` | Privileged paths outside Play requirements |

---

## Dependencies

AX id: `wwn.settings.dependencies`. Built from
[`dependencies/wawona/settings-deps.nix`](../dependencies/wawona/settings-deps.nix)
and shipped as `SettingsDependencies.json` for **this** product only. Never copy
another platform's list. Regenerate with `cargo xtask gen settings-deps`.
Each row is Okular-style: version, description (`role`), SPDX `license`, and
`url` (source or project site; Open Website in the detail UI). Rule:
[`agent-rules/wawona-settings-dependencies.md`](agent-rules/wawona-settings-dependencies.md).

---

## About (diagnostics)

| Control | Type | Platforms | Description |
|---------|------|-----------|-------------|
| Version | Info | All About hosts | CalVer marketing version (`CFBundleShortVersionString` / `versionName` / Cargo) |
| Build | Info | All About hosts | Build number as its own row (`CFBundleVersion` / Android `versionCode` / `WAWONA_BUILD_NUMBER`) |
| Platform / Install | Info | Apple Settings | Host OS + version + uname machine; install channel (TestFlight, App Store, TrollStore, Sileo, Sideload, Simulator, macOS) |
| Copy Recent Logs | Button | Apple, Android, Linux | Copies a GitHub-ready report (version, host, install, active machine without secrets, last ~2000 log lines) |
| Copy Active Machine Logs | Button | Apple Settings | Same header plus only lines tagged with the active machine id |
| Report a Bug on GitHub | Button | Apple, Android, Linux, watchOS | Opens `Wawona/Wawona` issue form `bug.yml` with platform, install channel, version, host OS, and recent logs filled. Also copies the full report to the clipboard (except tvOS/watchOS) |
| Wawona.io | Link | All About hosts | Subtext is documentation and downloads. Button: Visit. Opens `https://wawona.io` |
| Author | Link | All About hosts | Subtext is Alex Spaulding. Button: Visit Portfolio. Opens `https://aspauldingcode.com`. There is no separate Portfolio row |
| GitHub | Link | All About hosts | Subtext `github.com/aspauldingcode`. Button: View Profile |
| X | Link | All About hosts | Subtext `@aspauldingcode`. Button: Follow. Icon is a 24px rounded square like the other About logos |
| LinkedIn | Link | All About hosts | Subtext `linkedin.com/in/aspauldingcode`. Button: Connect |
| Ko-fi | Link | All About hosts | Subtext Buy me a coffee. Button: Support |
| GitHub Sponsors | Link | All About hosts | Button: Sponsor |
| Source Code | Link | All About hosts | Subtext `github.com/Wawona/Wawona`. Button: View on GitHub |

Sideloaded iOS IPAs have no TestFlight crash pipeline. TestFlight testers should send **Beta Feedback** from the TestFlight app *and* paste copied logs on GitHub. Full steps: [`reporting-bugs.md`](reporting-bugs.md).

---

## About (diagnostics)

| Control | Type | Platforms | Description |
|---------|------|-----------|-------------|
| Version / Platform / Install | Info | Apple Settings | CalVer, host OS + version + uname machine, install channel (TestFlight, Sideload, App Store, Simulator, macOS) |
| Copy Recent Logs | Button | Apple Settings | Copies a GitHub-ready report (version, host, install, active machine without secrets, last ~2000 log lines) |
| Copy Active Machine Logs | Button | Apple Settings | Same header plus only lines tagged with the active machine id |
| Report a Bug on GitHub | Button | Apple Settings | Opens `Wawona/Wawona` issue form `bug.yml`. Paste the copied report into Copied diagnostics |

Sideloaded iOS IPAs have no TestFlight crash pipeline. TestFlight testers should send **Beta Feedback** from the TestFlight app *and* paste copied logs on GitHub. Full steps: [`reporting-bugs.md`](reporting-bugs.md).

---

## Platform-Specific Defaults
 
| Setting | macOS | Windows | iOS | tvOS | Android | Linux | web / other |
|---------|-------|---------|-----|------|---------|-------|-------------|
| Force SSD | Off (toggle) | Off (toggle) | Always SSD (no row) | Always SSD (no row) | Always SSD (no row) | Always SSD (no row) | Always SSD (no row) |
| Multiple Clients | On | On | On | On | On |
| Color Operations / HDR | On | On | On | On | On |
| Vulkan Driver | KosmicKrisp (Apple Silicon + macOS 26+), else moltenvk | moltenvk | moltenvk (GPU bundle) | system | system |
| OpenGL Driver | angle | angle | angle (GPU bundle) | system | system |

---

## Storage

- **macOS / iOS**: `NSUserDefaults` (UserDefaults)
- **Android**: `SharedPreferences`

Keys use camelCase (e.g. `autoScale`, `waypipeSSHHost`). Some keys differ by platform (e.g. `ForceServerSideDecorations` vs `forceServerSideDecorations`).
