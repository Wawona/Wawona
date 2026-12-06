---
name: wawona-priors
description: Index of Wawona agent knowledge already captured in Cursor rules and skills. Use at task start to pick the right rule/skill instead of rediscovering incidents. Pointers only. Do not duplicate rule bodies.
---

# Priors index (pointer only)

Open the named rule/skill. Do not copy the body here. After adding a rule or
skill, add one row. Capture flow: `wawona-learn`.

## Skills (this set)

| Skill | When |
|-------|------|
| `wawona-rag` | Any fact, repo, gate, patch, protocol |
| `wawona-write` | Editing Wawona / wwn-* software |
| `wawona-learn` | Durable finding this session |
| `wawona-caveman` | Forced caveman-full voice (+ upstream `caveman` skill) |
| `wawona-carplay-lab` | Playport physical-iPhone CarPlay lab; private runtime identity and pairing. |
| `wawona-vphone-lab-recover` | Dead / stale vphone lab. Sock refused. Stuck SSH wait. |
| `wawona-ios-min-os` | iOS 15.0 min OS on the iOS 27 SDK; bundled archives at 13.0 or higher. ObjC needs its own deployment flag. One ANGLE, one MoltenVK. Never downgrade SDK. |
| `wawona-ios-sim-runtime` | iOS Simulator dogfood: backend ladder, ffmpeg nativeDeps, Watch vs phone, half-sheet, AUTO_START, lab-synth guest name. |
| `wawona-staticcpu-shm-tip` | Mode A StaticCpu SHM tip: DIFF-before-buffer, release, synthesize attach, exclusive UDID, 800x600 gap. |
| `wawona-flake-consumer-rename` | After renaming a flake input/repo (e.g. iLand), bump every consumer tip + follows before claiming eval green. |
| `wawona-ios-link-contract` | Fail before compile when Sources membership or C symbol missing. |
| `wawona-gh` | GitHub issues/milestones/PRs/`gh run`. Shell + local `gh`. No GitHub MCP. |
| `wawona-relay-ios-hypervisor` | Mode B iOS Hypervisor.framework via Relay. Not QEMU HVF. |
| `wawona-relay` | Linux VMs / OCI / Mode A wasm. Mode A bench + PageTranslate. |
| `wawona-formal-verification` | Verification report + Relay Kani/Verus. Matrix navigation, helpers, severity. |
| `wawona-mission-critical` | Risk tiers, AI parity, proof obligations, security baseline, release evidence. |
| `wasm-packages-gha` | Store WASI P1 sources now live in `repo.wawona.io` `catalog/wasm/src/p1`. Not laptop publish. |
| `wawona-wasm-cli-ports` | Port CLI to WASI P1 vs WASIX inside `catalog/wasm`. `abi` is a field. GTK4 is `wasm/lib`. No stubs / nixpkgs2wasi. |
| `wawona-package` | Before any dependency or package compile: write LIBC, TEXT, GPU. Android is Bionic. cairo, harfbuzz, pango are not substitutes. |
| `wawona-host-wayland` | Host-Wayland pivot: bridge, rootless Mac present, proof/bench, forced VK/Zink. |
| `repo-wawona-io-catalogs` | Dual wasm/deb catalogs; GHA build vs catalog host split. |
| `wawona-remote-only` | Product: remote pairing + SSH/waypipe. No on-device VM/wasm/container/shell ports |
| `wawona-machine-types` | Machines UI: paired remotes only (retire Native/VM/Container picker) |
| `wawona-machine-card-actions` | Machines grid Focus/Stop/Edit/Delete must fit inside card. No ViewThatFits HStack clip. |
| `wawona-ios-native-shell` | Every Start = Wawona Terminal (`$ argv` + CLI logs). Native Shell = live zsh. No StartupLog preview / first-frame auto-dismiss. |
| `wawona-ghostty-host` | Terminal grid = Zig libghostty (`Wawona/Ghostty`, `wwn-ghostty`). Native chrome only. No GhosttyKit. |
| `wawona-nix-format` | RFC 166 nixfmt-tree; never alejandra. |
| `wawona-no-alejandra` | Alejandra forbidden; use nixfmt per wawona-nix-format. |
| `wawona-nix-less-mac` | Mac tip/proof/bench without Nix; inventory what CI still needs flakes for. |
| `wawona-host-wayland` | Host-Wayland pivot; nix-less Mac tip; `cargo xtask proof` / `bench`. |
| `wawona-apple-swift` | Apple compositor Swift/SwiftUI. Always load `swiftui-pro` + `swiftui-expert-skill` first. |
| `wawona-android-compose` | Android Kotlin/Compose. Always load `compose-agent` + `modern-jetpack-compose` first. |
| `wawona-appium` | Mode A Appium UI on GH runners. Tip host app + clean launch; Darwin catalog = Colima only; Present surface PNG; no local-bundle. |
| `wawona-store-archive-preflight` | Apple beta release archive/export all targets and IPA checks before the first ASC upload; simulator-only gates miss embedded Watch device compile failures. |
| `wawona-swiftui-backports` | iOS 15 `WawonaBackport` shims. Wins over upstream SwiftUI skill modernization. |
| `wawona-icon-composer` | Layered icon drafts, native rendering, shared IDE tooling. |
| `wawona-exact-contract` | Exact Machines/Settings Contract UI. Load with Exact `llp-orient`. `no-tells` + ALL_TARGETS. Dual-run M1-M8: `wawona-exact-dual-run`. Forced Exact: `wawona-exact-forced`. No Expo RN MCP; Exact CLI + AGENTS.md. |
| `wawona-exact-ui-design` | Exact chrome: load `frontend-design` / `impeccable` / `better-*` / `web-design-guidelines`; Contract-safe only (no React/hex tells). |
| `wawona-asteroid-native-paint` | Asteroid ExactKit paint = 1:1 qml-asteroid / helloworld / stock Asteroid apps. Headless CPU smoke ≠ product look. |
| Exact `llp-orient` / `llp-create` / `exact-panel` / `exact-orchestrate` | Exact checkout skills (symlinked into `~/.agents/skills`). |

## Rules (hard gates)

| Rule | When |
|------|------|
| `wawona-mission` | Ambiguous product call |
| `wawona-context` | Stack priors + MCP tool map |
| `wawona-all-targets` | `ALL_TARGETS` / aliases; read `platforms.json` |
| `wawona-agent-learn` | This learn loop |
| `wawona-caveman-full` | AlwaysApply: caveman full, not lite |
| `wawona-mission-critical-assurance` | Risk-tiered evidence for critical and AI-authored changes |
| `wawona-rust-first` | New Wawona-owned logic; Exact chrome forced (`wawona-exact-forced`) |
| `wawona-exact-forced` | Pure Rust policy + forced Exact Machines/Settings chrome. Hard reject iced/egui. |
| `wawona-exact-native-controls` | Exact chrome: native host adapters only; no web fakes or WKWebView product shell. |
| `wawona-asteroid-native-paint` | Asteroid Exact UI must match native qml-asteroid / stock apps 1:1 |
| `wawona-uniffi-domain` | Product domain vs `WWNCore*`; no JFFI fork |
| `wawona-nix-generated` | Generated files are Nix outputs; never git-track UniFFI |
| `wawona-repo-dag` | Flake input / registry key; rename cascade → skill `wawona-flake-consumer-rename` |
| `wawona-product-map` | Which product you are touching |
| `wawona-mode-a-b` / `wawona-ios-mode-b-channels` | Store vs TrollStore vs Sileo |
| `wawona-macos-mode-a` / `wawona-macos-no-appstore` | macOS in-window vs SIP |
| `wawona-macos-prefpane` | PrefPane retired. In-app Global Settings only |
| `wawona-global-settings-exclusive` | One Global Settings host per platform. In-app only |
| `wawona-apple-sidebar-icons` | Section-tinted SF Symbols in Machines/Settings sidebars; accents on detail too |
| `wawona-welcome-alert` | First-launch Welcome alert copy identical on Apple, Android, Linux |
| `wawona-iland-mode-b-desktop` | Desktop dylib / Take Over |
| `wawona-mode-b-watchdog-safety` | `watchdogd` / IOWatchdog |
| `wawona-compositor-backend` | Aqua nested vs Classic DRM |
| `wawona-nested-compositor-cursor` | Host cursor on niri/weston |
| `wawona-inprocess-cairo` | Nested weston teardown |
| `wawona-native-compositors` / `wawona-optional-software` / `wawona-port-fidelity` | Weston/Niri as debs/wasm; keep-set; waypipe equivalence |
| `wawona-relay-wasm` | WASI Runtime on every target including watchOS |
| `wawona-relay` | One L3′ engine: Linux VMs, OCI-in-VM, Mode A wasm. Never QEMU/UTM |
| `wawona-staticcpu-shm-tip` | Mode A StaticCpu SHM tip: DIFF-before-buffer, lab-synth guest name, evidence order |
| `wawona-relay-ios-hypervisor` | Mode B iOS/iPadOS Hypervisor.framework window (not HVF-via-qemu) |
| `wawona-linux-vms-relay-runtime` | NixOS VMs; Mode A/B engines; no QEMU/UTM |
| `wawona-platform-targets` | Four-state gates. Wawona Terminal = Zig libghostty + native chrome. Toolbar keys are `Wawona/ToolbarKeys`. |
| `wawona-ios-min-os` | iOS 15.0 min OS for the app on every channel; iOS 27 SDK; one ANGLE + one MoltenVK |
| `wawona-ios-app-entry` | Mobile `@main` / no client C `_main` / XDG_RUNTIME_DIR before compositor |
| `wawona-ios-link-contract` | Membership + called C symbols before Apple app compile |
| `wawona-apple-swift-skills` | Must install/use SwiftUI + Swift concurrency/testing skills for Apple UI |
| `wawona-android-compose-skills` | Must install/use Compose + Android skills for Kotlin UI |
| `wawona-appium-ui-gh` | AlwaysApply: Appium skills for Mode A UI on GH runners; red UI jobs must be fixed with Appium |
| `wawona-test-tip-app` | AlwaysApply: tip build + clean launch for every Appium/agent-device/smoke; never `/Applications` |
| `wawona-machine-start-placement` | Start Prompt / New Tab / New Window; gate on windowing |
| `wawona-apple-swift-glue` | Rust + Swift only; zero ObjC product classes |
| `wawona-swinging-bridge` | Not Desktop, not LockScreen |
| `wawona-test-control` / `wawona-agent-device` | Local dogfood / vphone (not GH Mode A Appium) |
| `wawona-agent-sim-linux` | Linux host: iOS Simulator via Developing-Gamer/agent-sim (not Appium Gate, not vphone) |
| `wawona-agent-device-multitouch` | Wayland client taps |
| `wawona-android-jbr` | Android Gradle / Studio JBR 21 |
| `wawona-local-before-ci` | Link/eval before push |
| `wawona-nix-format` | nixfmt prove floor; flake formatter = nixfmt-tree |
| `wawona-no-alejandra` | Never alejandra on Wawona |
| `wawona-nix-less-mac` | Mac product path without Nix |
| `wawona-branch-workflow` | `development` vs `master` |
| `wawona-asc-swift-support` | ITMS-90426 |
| `wawona-release-assets` | Ship filenames; macOS DMG drag-install |
| `wawona-settings-permissions` | Permissions, Launch Agents, Open at Login, Menubar/Tray, Check for Updates (`host_lifecycle`) |
| `wawona-no-em-dash` | Copy |
| `wawona-host-keymap-bridge` | Keyboard / IME. Bridge host TIS / KeyCharacterMap. No Settings layout. |
| `wawona-gh` | `gh` via Shell. No GitHub MCP. Authorship ban is not a `gh` ban. |
| `wawona-github-funding` / `wawona-discord-github-webhook` | New org repos |
| `wawona-vphone-*` / `wawona-trollstore-*` | Mode B lab / tipa |
| `repo-wawona-io-*` | Dual wasm/deb catalog host (`repo.wawona.io`) |
| `wawona-wasm-cli-ports` | Two lanes for CLI→wasm inside `catalog/wasm`. No nixpkgs scrape. Do not recreate deleted port repos. |
| `wawona-package` | Fail closed on libc and text-stack guesses before compile. Android Bionic. cairo is not harfbuzz and not GLES. |
| `wawona-native-over-wasm` | No wasm twin of native-all-targets CLIs |
| `wawona-optional-software` | Unbundle Wayland clients to wasm/deb. Keep zsh, uutils, fastfetch. Debs skip App Store patches. |
| `wawona-machine-types` | Paired remote only. See `wawona-remote-only`. |
| `wawona-machine-card-actions` | Card action chips always inside glass; Flow measure + card hug height |
| `wawona-ios-native-shell` | Apple-mobile Wawona Terminal Start. No splash stub. Fake `weston_terminal_main` is not a shell. |
| `wawona-apple-mobile-mode-a-backends` | Mode A SSH/zsh/uutils/`system()`: wwn-* owners, no Swift backends, patch budget, iOS 15 |

## Hard-won (do not re-learn)

- Apple-mobile Mode A shell backends stay in **wwn-coreutils** (uutils pin +
  `safe-subset.txt`), **wwn-ssh** (libssh2), **wwn-zsh**, **wawona-pty**
  dispatch. Wawona links only. No NIOSSH / ios_system product path. Rule:
  `wawona-apple-mobile-mode-a-backends`.
- Apple-mobile Native Shell → Terminal Start must run in-process zsh
  (`wwn_pty_session_start` + `wwn_term` + inject). Never ship
  "Native Shell starting" as the UX. Tip `weston_terminal_main`
  (`mobile-weston-terminal.c`) is fake SHM chrome, not a shell. User
  saying "weston terminal" often means Wawona Terminal. Rule/skill:
  `wawona-ios-native-shell`. RAG: `ios-native-shell-terminal.md`.
- watchOS **always** enables Cargo `coreutils` (in-process uutils safe
  subset), same as iOS. Do not size-gate it off. Weak `wawona_coreutils_main`
  stub only on arm64_32 (`!__LP64__`); never on arm64. Stale WATCHOS-SCOPE
  "coreutils excluded" prose is superseded. RAG: `watchos-coreutils.md`.
- Verification report: navigate `docs/verification-matrix.md`, run
  `scripts/verify-*.sh`, keep one helper implementation. Pinned tools error;
  unpinned research provers warn. Ruleset needs pass-wrapped `gh` (unset stale
  `GH_TOKEN`). Skill `wawona-formal-verification`.
- GitHub mutations are `gh` via Shell. No GitHub MCP. WebFetch GET cannot
  create issues or milestones. `Wawona/issues` is 404. Use `Wawona/Wawona`.
  A git-authorship ban is not a `gh` ban. Skill `wawona-gh`.
- `watchdogd` SIGTRAP + armed IOWatchdog = XNU panic. Path B ACK first.
- In-process weston: no `cairo_debug_reset_static_data`.
- Nested compositor draws its own cursor. Hide host overlay.
- iOS zsh: user `*.sh` is `source`'d in-process. `chmod` is in the uutils
  subset **and** `wwn_safe_subset` in `wawona-dispatch.c`. `uu_chmod` in
  `libwawona.a` is not enough if the C table omits `chmod` (then
  `command not found`). Mach-O/ELF still refused. Do not treat `./file.sh`
  as 2.5.2 native exec.   `usr/bin/zsh` and `usr/bin/sh` are 755 comment
  placeholders. Never source them. Bare `zsh`/`sh` is the current
  interpreter (not a nested zsh). `./file.sh`, `file.sh`, and a full
  path run the script (no `sh` prefix).   `./file.wasm` / `file.wasm` run
  Relay (no `wasm` prefix). Ctrl+C is VINTR (0x03 / SIGINT), not SIGTERM.
  iOS `copy:` must not turn it into Ctrl+Shift+C while the PTY is
  active. PTY sets an in-process interrupt flag, fails stdin/stdout
  `read`/`write` with `EIO` (uutils `write_all` retries `EINTR`), and
  calls `wawona_wasm_request_interrupt` (epoch + shut Wayland sockets).
  Do not `pthread_kill(SIGINT)` the zsh thread while wasm is on that
  stack. Dispatch returns 130; zsh `errflag` stops `while yes`. GUI wasm
  windows die with the socket (`client_disconnected`). Do not
  `commit_string` Ctrl+letter when a terminal owns the PTY. Steal Copy
  back with `copy:` → VINTR and `UIKeyCommand` while the terminal is
  active. `iscom` uses `wwn_inproc_runnable_path` so
  hashcmd sees scripts and wasm without Unix X_OK. Shell CLI proof needs
  Machines client `weston-terminal`, not nested `weston`. Simulator
  profiles: write `wawona.machineProfiles.v1` as JSON **NSData** in the
  container plist. `defaults write -string` loses to `dataForKey`.
- Global `DYLD_INSERT_LIBRARIES` kills Apple `arm64e` `/bin/*`. Prefix insert
  on the compositor exec only.
- macOS Aqua weston needs bundled `Resources/bin/weston` plus
  `libweston-13` / `lib/weston` / `share/weston`. Skinny `/Applications`
  drop them. Restage from store
  `wawona-macos`. In-process `--backend=wayland` is the missing-bin
  fallback. niri Aqua is nested only. Knowledge:
  `macos-aqua-weston-bins.md`.
- `launchctl disable` WindowServer is sticky. Missed restore panics login.
- Wayland client taps need Multi-Touch. Touchpad "success" is often a no-op.
- Tipa: bump `CFBundleVersion`. Never install under `/var/jb/Applications` (179).
- Apple-mobile LC_MAIN: `Darwin/Sources/Main.swift` on iOS/iPadOS/tvOS/visionOS
  app targets. Mobile entry is `UIApplicationMain` (iOS 15 floor). Never
  leave process entry to `libgbm_es2_demo.a` C `_main`. Archive rename is
  `-Dmain=gbm_es2_demo_cli_main` only; product ABI stays
  `extern C gbm_es2_demo_main`. Do not `-Dmain=gbm_es2_demo_main`
  (redefinition). Set `XDG_RUNTIME_DIR` to `preferredSharedRuntimeDir`
  (`/tmp/wawona_sim_<uid>_<udid8>` per UDID) before host compositor start.
  Simulator profile inject: `defaults import`, not raw plist rewrite. Env into
  guest: `SIMCTL_CHILD_WWN_AUTO_START_MACHINE=<id>` (plain `launch -e` is argv).
  AUTO_START may leave Connected=0; trust stderr. Rule
  `wawona-ios-app-entry`. Skill `wawona-ios-sim-runtime`.
- Mode A StaticCpu SHM (2026-10-15): waypipe often
  `OPEN_FILE → BUFFER_DIFF → PROTOCOL`. Import with empty `buffers` map =
  ghost frame + `all buffers are held`. Skip-empty, release-all, create_buffer
  catch-up, attach synthesize from `last_file`, prefer 200x200 over 64xN for
  160000 bytes. Lab-synth guest dir = `wawona-nixos-guest-4k` not `guest-4k`.
  AUTH + 64x625 present ≠ 800x600 weston-smoke face. Completely complete stays
  0% until store TF. Skill `wawona-staticcpu-shm-tip`. RAG
  `staticcpu-shm-tip.md`. Rule `wawona-staticcpu-shm-tip`.
- Mode B TrollStore proof device is `vphone wawona-jb`. Do not wait for
  STARDUST. TXM MAP_JIT `EPERM` and Metal nil are proven on that guest.
  iOS VMs wait on Relay. Fail closed. No QEMU product path. Linux guests
  stay slim; display is Wayland / iland. Relay owns VMs, containers, and
  wasm. Mode A is store-compliant. Mode B may JIT the same Relay CPU.
  Official tipa embeds NixOS disks only after Relay frames. Do not fake
  MAP_JIT write+exec. `launchNiri` must return before `niri_main` when
  `MTLCreateSystemDefaultDevice` is nil. Do not spin ANGLE.
- Watch-bearing IPA needs `SwiftSupport/`. Watchless tvOS/visionOS must not.
- Viewporter WLCS source-size failures come from expanding input bounds through the CSD crop path. Track presented bounds for viewport surfaces; see `docs/testing/wlcs-conformance.md`.
- C exports supplied by linked upstream Terminal source must not be wrapped again in Wawona's UniFFI bridge. Prove with a local Rust test build before pushing.
- Prove `ld` locally. Do not burn Gate: products to discover duplicates.
- Relay Wasm ships on every target. Do not size-gate watchOS off.
- hello-wasi-gui (`wl_shm`) must run on Watch Machines Start. Transfer is not run.
- Machines grid card actions (Focus/Stop/Edit/Delete): never
  `ViewThatFits(HStack)` before `MachineActionFlow`. Nil proposal width
  under LazyVGrid made Flow report one-row height then clip Delete.
  Always flow-wrap; `resolvedMaxWidth` ~2 chips/line; card
  `fixedSize` vertical before stretch. Rule/skill:
  `wawona-machine-card-actions`. RAG: `machine-card-actions.md`.
- Machines are **remote only** (paired Linux / SSH+waypipe). No product
  Native Shell, on-device VM, container, or Wasm kinds. Rules
  `wawona-remote-only` / `wawona-machine-types`. Legacy local kinds may still
  load until schema migrate; do not offer them as new machines. Catalog wasm
  builds (if any remain as optional channels) are not Machines kinds. Android Start uses JNI
  `nativeRunWasm`. Do not `-lwawona_wasm` until `libwawona_wasm.a` exists
  (current Android package is header-only).
- nixpkgs Swift rewrite: STEP 0 must show Swift **6.2.x** and
  `swiftPackages.stdlib` before migrating recipes. Wawona flake.lock measured
  2026-10-06 still had Swift **5.10.1** (no stdlib). Stop and bump nixpkgs.
  Knowledge: `nixpkgs-swift-packaging.md`.
- Port = substitute platform, not client. Waypipe Linux build is the reference.
- Graphics keys live in L1 `iLand`. Never L0 toolchain. Never invert DAG.
- iOS min OS is **15.0** on every channel against the iPhoneOS 27 SDK
  (Xcode 27 refuses lower). Never downgrade the SDK. One ANGLE, one
  MoltenVK, Wawona patches. Rule `wawona-ios-min-os`.
- iOS IOMFB ABI lives in L3′ `wwn-iomfb-rs`. L4 Mode B links `ios.nix` /
  `libwwn_iomfb.a`. Do not grow frozen `wwn-iland-iomfb`. L1 must not import
  the crate. GhidraVibe: `POST /load_program` body `{"file": guest Mach-O}`,
  then `GET /switch_program?program=/IOMobileFramebuffer`. `dyld_import_image`
  defaults to the host macOS DSC (wrong product).
- vphone `wawona-jb` is the IOMFB framebuffer proof. It is not MAP_JIT
  write+exec (TXM can set `CS_DEBUGGED` and still `EPERM`). VMs are Relay,
  never QEMU. Stuck lab: recover from process + sock connect, not
  `booted=true`. `nohup` relaunch. Never foreground `vm launch` in an
  agent Shell. Never `pkill -f vphone` to stop a waiter. Skill
  `wawona-vphone-lab-recover`.
- No real `/dev/dri` / kernel DRM. iland userspace only.
- Android Gradle JVM is JBR 21 (Studio embedded, or Linux `jetbrains.jdk-no-jcef-21`).
  Never export Nix OpenJDK into Android Studio.
- wwn-igetty / Mode B TTY / Doorman is the Linux framebuffer console, not a
  Machines profile. Machine Configuration must never list it.
- Host keymap is a bridge. Soft printable text is TI v3. Do not restore
  `charToLinuxKeycode` or a Settings layout picker. Nested weston/niri use
  the trimmed us/evdev tree, not a full `xkeyboard-config` dump.
- Weston wallpaper is honeycomb `data/background.png`. Never
  `pattern.png` (indexed-color; cairo fails; only solid color shows).
- Machines + Settings share one SwiftUI sidebar (`WawonaMainWindowView`)
  under `Sources/WawonaUI` on macOS / iOS / iPadOS / tvOS / visionOS.
  Product hosts embed `WawonaRootView` (iOS/tvOS/visionOS SceneDelegate
  + Vision shell). Apple TN3154:
  `NavigationSplitView` + `List(selection:)` + `.listStyle(.sidebar)`.
  iPhone is the same sidebar+toggle as iPad/macOS. Always inject
  regular width so the split never becomes a back-arrow stack.
  Portrait starts `.detailOnly` + `.prominentDetail`. Toolbar overlay
  search on iPad + `endEditing` on selection/column change. iPhone
  Machines uses the iOS 26 Messages/Mail bottom search: `.searchable`
  at default placement plus `WWNPhoneIntegratedSearchToolbar`
  (`searchBarPlacementBarButtonItem` in the visible controller's
  `toolbarItems`, flexible space, prominent +). Not
  `DefaultToolbarItem(kind: .search)`. No custom capsule. No 44/56pt +.
  Watch stays compact. Watch globals are in-app
  `WatchGlobalSettingsView` (wrist). Do not restore Settings-Watch.bundle
  or `WatchUIContractAdapters`. Section *order* is Rust `settings_catalog`.
  Global Settings exclusivity: in-app only
  (`wawona-global-settings-exclusive`). Never PrefPane / Settings.bundle.
  Swift `GlobalSettingsCatalog` is frozen Label/symbol + field visibility.
  ObjC `WWNPreferences` still builds leftover inventory rows. Do not add
  rows. UIKit settings sidebar is not compiled on Apple mobile. `WWNCore*`
  stays. Nix git flakes omit untracked new `.rs` **and** `.swift` until
  staged or in HEAD. `MachineProfileDomain.swift` / `MachineEditorDomain.swift`
  being untracked made `.#wawona-ios-app-sim` fail with `cannot find` those
  types.
- iPhone / tvOS client chrome is a Safari-style overview (#84), not
  iPad/visionOS scenes. `square.on.square` opens cards with Wayland
  previews. Swipe up (or `xmark`) closes. Last-tab close leaves the
  session (Machines). Do not restore `WWNClientTabStripView` or a top
  `TabView` chip strip. Apple has no public Safari tab-overview class.
- iOS Settings → Desktop appears only on Mode B tipa / Sileo
  (`profile-ios-mode-b`, `WWN_MODE_B`). Store IPA omits it. MCP
  `ios`/`desktop` stays forbidden (App Store row). The section is
  iLand IOMFB + wwn-igetty, not SpringBoard in the store build.
- Darwin `rustPlatform.buildRustPackage` cargoBuildHook targets host
  Darwin even if `CARGO_BUILD_TARGET` is Android. Force `buildPhase`
  `--target aarch64-linux-android` and install only that `libwawona_wasm.a`.
  Same class: `cargoInstallPostBuildHook` copies
  `target/aarch64-apple-darwin/release-tmp` after a custom Apple-mobile
  `cargo rustc --target`. Set `dontCargoInstall = true`, skip
  `runHook postBuild`, and `installPhase` the cross
  `libwawona_relay.a` only. Never a host `.dylib` (watchOS ld prefers it).
- Android `.#wawona-android` must not `builtins.pathExists` the wasm
  archive at eval time. That misses an archive this same build is about
  to produce, so JNI stayed weak (`wawona_wasm_run not linked`). Always
  `-L` / `-lwawona_wasm` now that the Relay recipe ships the `.a`.
- Smithay `register_core_shell` must store `seat_state` **before**
  `set_keymap_from_string` / `set_data_device_focus`. Otherwise
  `SeatHandler::seat_state()` panics: seat must be initialized before
  dispatch. That killed iOS boot after the HostKeymapBridge cutover.
- `niri --session` unsets `WAYLAND_DISPLAY`. Nested niri is
  `NIRI_BACKEND=nested` only. Never pass `--session` on Aqua.
- visionOS VM/container kinds are **forbidden** (Swift +
  `wawona-platform-targets`). RAG markdown and `get_capability` (`_CAPS`
  in `wwn-mcp/src/wwn_mcp/contribute.py`) must both say forbidden. The
  Python table is what MCP returns even after a markdown reindex. User
  test of VMs on Vision is fail-closed, not a gate flip.
- Android `.#wawona-wasm-android` is Relay `registryFragment`
  (`import/wasm/.../android.nix`). Editing sibling `wwn-wasm` alone does
  not change the Wawona flake until `wwn-relay` is overridden or bumped.
- iOS/iPadOS OSK exclusive zone: per-machine
  `resizeDisplayForVirtualKeyboard` (inherit global, default on). When on,
  shrink `wl_output` **and** layout the present plate in the remaining
  rect above the IME (postmarketOS / Phosh). Hardware keyboard: no resize,
  no offset. Do not overlay UIKit selection handles on client glyphs.
- Upstream SwiftUI QoL is PR #168 (`swiftui-redesign`, merged 2026-09-05).
  `development` already contains it. No further open SwiftUI PRs.
- Apple machine runtime apply stages legacy transport keys in `NSUserDefaults`.
  Never recapture those staged values as global defaults for another machine.
  Global settings update `wawona.globalSettingsSnapshot.v1`; runtime resolution
  merges explicit machine overrides over that canonical snapshot. Knowledge:
  `docs/settings.md`.
- Host Copy/Paste is macOS Edit menu / hardware keyboard through
  `wl_data_device`. Multi-Touch long-press is `wl_touch`; the client
  toolkit owns handles and the Copy menu. Never overlay UIKit or
  Android selection handles or a host ActionMode on Wayland glyphs.
  `characterRangeAtPoint` stays nil.
- Multi-Touch is Smithay `TouchHandle` (`inject_touch_*`). Custom
  `TouchState` only tracks contact ids. One-finger drag is `wl_touch.motion`,
  never host `wl_pointer.axis`. Pointer + `BTN_LEFT` only for nested
  weston/niri chrome, or the off-by-default `TouchPointerEmulation` pref.
- `repo.wawona.io` is two catalogs. Wasm is App Store / Play only. Debs split:
  Sileo iOS jailbreak (rootless/rootful) vs Termux Android sideload (not
  jailbreak, not Play). APT is repo root. `where_to_edit` must not treat the
  hostname as the `wawona.io` website.

Canonical prose: `Wawona/docs/` and `wwn-mcp/knowledge/wawona/`.

- Native over wasm (no uutils twin in `/wasm/v1`): rule `wawona-native-over-wasm`, list `catalog/wasm/src/p1/scripts/native-all-targets.txt`.
- CLI→wasm: two lanes only, both inside `repo.wawona.io` `catalog/wasm`. `abi = wasi-p1` or `abi = wasix`. GTK4 is `catalog/wasm/lib/gtk4`. Never `nixpkgs2wasi` stubs. Do not recreate `Wawona/wasm-packages` or `Wawona/wasinix`. Skill/rule `wawona-wasm-cli-ports`. GitHub #172-#177 closed wontfix.
- Before compiling a Wawona dependency or package, write `LIBC`, `TEXT`, and `GPU`. Android Termux is Bionic, not glibc. cairo, harfbuzz, and pango are separate libraries. Linking cairo does not provide GLES. New deb: `catalog/deb/<kind>/<name>/`. Do not use a `packages/` recipe directory (APT file `Packages` owns that name). Verdict is `package-doctor`, not `nix build` exit 0. Skill/rule `wawona-package`.
- Port GitHub repos deleted 2026-10-12: `wwn-weston`, `wwn-niri`, `wwn-foot`, `wwn-kmscube`, `wwn-fastfetch`, `wwn-phoon-rs`, `wwn-neovim`, `wwn-xfce`, `wwn-sway`, `wwn-kde`, `wwn-gnome`, `wwn-hyprland`, `wasm-packages`, `wasinix`. Wawona inputs `repo.wawona.io` and merges one `registryFragment`. In-app trees are `catalog/deb/<kind>/<name>/in-app`. Debs do not import `apple-mobile.nix`. `wwn-toolchain` does not input the catalog. RAG: `catalog-grid.md`.
- Do not bundle UTM-SE (GitHub #33 closed wontfix). VM engine is Relay.
- Do not size-gate watchOS wasm (GitHub #156 closed wontfix). Relay wasm is required.
