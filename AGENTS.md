# AGENTS.md: Wawona

Guidance for AI agents working in this repository.

**Host-Wayland pivot (current north star):** one job is foreign-host Wayland
compositing. ExactUI launches Wayland apps. Own bridge (`crates/wawona-bridge`),
not waypipe-rs. No Relay/wasm product. Mac tip is nix-less. Forced Vulkan ICD
(KosmicKrisp on OS 26+, MoltenVK below); GL via Zink. Proof:
`cargo xtask proof mac-rootless` / `bench mac-present`. Gates:
`cargo xtask gate bridge|macos|ios|…`. Ship matrix:
`cargo xtask ship matrix` / `downloads-manifest` → `wawona.io/download/`
(+ `/downloads/` alias), ASC/Play via Ship: beta, jailbreak tipa/deb on
`repo.wawona.io` for iOS 13-27. Canonical:
`docs/agent-rules/wawona-host-wayland.md`,
`docs/agent-rules/wawona-ship-channels.md`.

**No em dashes** (U+2014) or word-joining en dashes in docs, UI, comments, or rules. Use a period, comma, colon, or parentheses. See `docs/agent-rules/wawona-no-em-dash.md` and `.cursor/rules/wawona-no-em-dash.mdc`.

## Use WWN-MCP for knowledge

Wawona's stack (Wayland/Smithay/Weston/Niri, Apple OS 26 + Liquid Glass, Android
Material 3 Expressive, the Vulkan/OpenGL paths, the Linux DRM/KMS/EGL/GBM display
stack that iland reimplements on Apple, macOS internals (Mach-O/dyld/Mach/XNU/
launchd) for reverse-engineering, App Store / Play Store compliance) is niche and
largely post-dates model training. A retrieval MCP server, **`wwn-mcp`**
(configured in `.cursor/mcp.json` as a **stdio** command. Same host model as
`uvx mcp-nixos`; there is no `mcp.wawona.io`), indexes the authoritative sources
plus this repo's own source, docs, and the extracted `wwn-*` patched-software
repos.

**Human contributors using AI:** follow
https://wawona.io/docs/contributor/wwn-mcp/ (install, host config, agent loop,
companion MCPs). Keep this `AGENTS.md` and Cursor rules loaded; still query MCP
for facts.

**Before answering or coding in these areas, query `wwn-mcp` and trust the
retrieved docs over your priors.** Key tools: `search`, `search_docs`,
`search_code`, `find_symbol`, `read_document`, `get_architecture`,
`list_repos` / `where_to_edit` / `get_capability`,
`list_protocols`/`get_protocol`, `list_patches`/`get_patch`.

See `.cursor/rules/wawona-context.mdc` for the always-applied context.


## Platform scope (`ALL_TARGETS`)

Authoritative list: repo-root [`platforms.json`](platforms.json). Cursor rule
`wawona-all-targets` (alwaysApply). Skill `wawona-exact-contract` for Exact UI.

When a prompt says **`ALL_TARGETS`** (or `APPLE_TARGETS` / `MOBILE_TARGETS` /
`DESKTOP_TARGETS` / `WEARABLE_TARGETS` / `TV_TARGETS` / `WEB_TARGETS` /
`EXACT_HOSTS` / `SHARED_CORE`):

1. Read `platforms.json`. Do not hardcode platforms from memory.
2. Touch every id in that alias. Prefer shared Exact Contract + Rust domain.
3. Report a per-target matrix (`implemented` / `verified` / `planned` /
   `blocked` / `forbidden` / `n/a`). Never silent omit.
4. Host-machine availability is not the product scope.

Exact Machines/Settings: sibling Exact `apps/wawona/app.contract`. Load Exact
checkout `AGENTS.md` + `wawona-exact-contract` + `wawona-exact-ui-design` +
Exact `llp-orient`. Exact has **no** dedicated Expo MCP; use
`bun scripts/exact.mjs` / `scripts/agent.mjs` (and `cargo xtask agent`). UI
craft skills (`frontend-design`, `impeccable`, `better-*`, …) apply hierarchy
and a11y only; never React/Tailwind/hex into Contract. Do **not** install
Expo RN / EAS skill plugins for Contract work. Keep `no-tells` clean.
Portable `symbol:` roles only across ALL_TARGETS.

## Agent learn loop (skills + RAG)

Software must **improve on** documented prior knowledge. Do not re-derive
gates, incidents, or recipes from model priors.

1. Query wwn-mcp first (even if a Cursor rule is already in context).
2. Read matching `.cursor/skills/wawona-*` (tracked: `docs/agent-skills/`).
   Start with `wawona-priors`, then `wawona-write`. Exact Machines/Settings:
   `wawona-exact-contract` + Exact `llp-orient`. `ALL_TARGETS` →
   `platforms.json` / rule `wawona-all-targets`. Catalog host work:
   `repo.wawona.io/.cursor/skills/repo-wawona-io-priors/SKILL.md`.
3. After a durable finding: skill `wawona-learn` (skill + rule mirrors +
   `wwn-mcp/knowledge/wawona/` + reindex). Do not leave it in chat.
4. User chat: caveman-**full** (forced; skill `wawona-caveman` + upstream
   `caveman`; rule `wawona-caveman-full`). Code/commits stay normal English.
   No em dash.

Rule: `wawona-agent-learn`. Knowledge: `wwn-mcp/knowledge/wawona/agent-learn.md`.

For **Nix/nixpkgs** facts (package/attribute names, options, `nix-darwin`,
`home-manager`, flakes, `noogle`, versions, binary-cache status), query the
companion **`nixos`** MCP server (utensils/mcp-nixos via `uvx mcp-nixos`) via
its `nix` / `nix_versions` tools instead of guessing. Use WWN-MCP's `get_patch`
for Wawona's own recipes/patches; use `nixos` for upstream nixpkgs.

For **building Apple/Android product apps**: Exact bun hosts via
`cargo xtask build|tip|archive` (sibling `../exact/apps/wawona`). No committed
`Wawona.xcodeproj` / root Gradle. Darwin needs **macOS 27 + Xcode 27** (SDK).
`cargo xtask deps get <sdk>` stages `.deps/<sdk>`; Exact links `libwawona`
through `WAWONA_LINK_ARGS`. Product iOS floor is Exact **17.0**. For simulator
UI automation prefer Exact tip + Appium / agent-device over Xcode schemes.
On a **Linux** agent host, iOS Simulator control is
[agent-sim](https://github.com/Developing-Gamer/agent-sim)
(`wawona-agent-sim-linux`); tip build still needs Darwin / CI unless a
Linux Exact builder is green.

For **CI / prebuilt distribution** (Wawona v2.5+ Fastlane beta lanes), read
`wwn-mcp/knowledge/wawona/fastlane.md` and use `cargo xtask secrets sync`
+ `cargo xtask secrets bootstrap-signing`. Query **Fastlane** (`project=fastlane`)
and **GitHub Actions** (`project=github-actions`) via wwn-mcp for upstream syntax.
Mutating GitHub (issues, milestones, PRs, runs) is local **`gh` via Shell**,
not MCP. Skill `wawona-gh`. Rule `wawona-gh`.

## Non-negotiable facts

- **Host keymap is a bridge, not a catalog.** Seat keymap comes from
  `HostKeymapBridge` + Smithay. Soft text is TI v3. No Settings layout picker,
  no `charToLinuxKeycode` tables. See `wawona-host-keymap-bridge` and
  `docs/keyboard-layouts.md`.
- **Wawona-owned code is Rust.** New daemons, helpers, and product logic are
  Rust. C/ObjC/JNI/UniFFI is glue for native UI and ABI only (dylib
  constructors, `WWNCore*` trampolines). Do not write a new Wawona program in C.
  Upstream ports stay in their upstream language. See
  `.cursor/rules/wawona-rust-first.mdc` and `docs/agent-rules/wawona-rust-first.md`.
- **Wawona Terminal = Rust libghostty-rs + UniFFI + native UI.** Repo
  `github.com/Wawona/Terminal` (flake `terminal`). Rust owns VT, key/mouse
  encode, selection, render frame, tabs, and shell attach. Native hosts
  paint (SwiftUI/AppKit/UIKit, SpriteKit, Compose, GTK). Shell backend:
  system login shell on macOS/Linux/Mode B; Wawona PTY on Mode A
  (`wawona-terminal-shell-backend`). No GhosttyKit, no product `.dylib` on
  Apple-mobile static. Zig surface / Metal atlas retired (plan S12 CoreText).
  atlas are retire targets. Credits: Ghostty MIT; libghostty-rs; Rootshell
  MIT iOS UX ideas. Toolbar keys: `github.com/Wawona/ToolbarKeys`. Rule:
  `wawona-ghostty-host`. Do not copy toolbar Swift back into
  `Sources/WawonaUI`.
- **Mission-critical assurance.** AI-authored code has the same gates as human
  code. Risk decides the tier. VM memory, MMU, CPU, virtio, privilege, watchdog,
  and display ownership changes require named laws tied to production Rust,
  bounded proof, an unbounded model when tractable, negative tests, and an
  explicit unproved list. Do not add Bend-2-generated C product logic. Bend 2
  laws for session, nav, clamp, SSH port, and protocol predicates live in
  `verification/bend/` and run as `cargo xtask prove bend` (checker plus
  `--verdict`). Stage 2 UI laws use that bridge: Contract action, `wawona-laws`,
  Bend model. Do not add a second navigator. `laws.lock` must change in the
  same edit as any law drop, rename, or rewrite. Org
  tool map and navigation: `docs/verification-matrix.md`. CI check
  **Verification report** (`verify-all.yml`). Skill `wawona-formal-verification`
  plus `wawona-mission-critical`. Factor clamp/sanitize/SHM bounds into named
  helpers; do not fork a second policy to "optimize".
- **FFI**: production compositor bridge is hand-written C `WWNCore*` (`src/ffi/c_api.rs`)
  wrapped by Swift (`Sources/WawonaApple/Present/WWNCompositorBridge.swift`) / JNI (`android_jni.c`), polling
  model. Do NOT use `objc2`/`cocoa`/`jni`/`ndk` Rust crates or UniFFI callbacks.
- **Product domain vs compositor ABI.** UniFFI owns machines, prefs, launch,
  validation. SwiftUI stays views (`Sources/WawonaUI`, `Sources/WawonaWatch`).
  Do not fork JFFI. Full Apple set is Wawona’s job. Generated UniFFI
  Swift comes from `cargo xtask backend` into `.build/` only (`wawona-nix-generated`). See
  `.cursor/rules/wawona-uniffi-domain.mdc` and
  `docs/agent-rules/wawona-uniffi-domain.md`.
- **Apple Swift/SwiftUI skills (mandatory).** Before editing Apple host UI,
  load `swiftui-pro` and `swiftui-expert-skill` (plus concurrency/testing
  skills when relevant). Skill `wawona-apple-swift`; rule
  `wawona-apple-swift-skills`. iOS 15 + `WawonaBackport` wins over upstream
  modernization advice.
- **Android Compose skills (mandatory).** Before editing Kotlin/Compose host
  UI, load `compose-agent` and `modern-jetpack-compose` (plus Android topic
  skills when relevant). Skill `wawona-android-compose`; rule
  `wawona-android-compose-skills`. Material 3 Expressive is Android 16+ only.
  In-app `SettingsDialog` only.
- **Smithay** `0.7`, `wayland_frontend` only.
- **iland (iLand). Two modes** (do not conflate):
  - **Mode A (default, App Store-safe):** static `libiland_userland.a`, in-window
    present via `iland_drm_set_present_callback` → `WWNIlandPresenter`. Used on
    macOS/iOS/iPadOS/visionOS/Android (tvOS/watchOS stubs). No SIP, no dylib inject.
    **macOS Mode A is mandatory:** SIP may stay enabled; DRM/KMS still renders
    inside a Cocoa window. Mode B work must never break this. See
    `wawona-macos-mode-a` and `docs/agent-rules/wawona-macos-mode-a.md`.
  - **Mode B (optional, macOS desktop-host only, planned):** ship
    `libwayland-mac.dylib`, load with `DYLD_INSERT_LIBRARIES` + Dobby when SIP
    allows (`WWNSipStatus`: SIP fully disabled via `csrutil disable`) **and** Settings →
    Desktop → Enable Desktop Replacement is on. Package
    `.#wawona-macos-desktop-host` only; never in `.#wawona-macos` / iOS /
    Android. Desktop/LockScreen are **coming soon**. Canonical doc:
    `docs/iland-mode-a-b-desktop.md`; Cursor rule `wawona-iland-mode-b-desktop`.
    **macOS 26:** never Take Over or LLDB-attach `watchdogd` (SIGTRAP panic).
    See `docs/agent-rules/wawona-mode-b-watchdog-safety.md` and Cursor rule
    `wawona-mode-b-watchdog-safety`.
    Wawona Swinging Bridge is separate (`docs/swinging-bridge.md`, `wawona-swinging-bridge`).
  - Query `project=macos-internals` for Mach-O/dyld/Mach/XNU/launchd details.
- **Rust backend is one Cargo build per slice.** `cargo xtask backend <slice>`
  builds the working tree into `.build/backend/<slice>` against the slice's
  prebuilt C libraries (`.deps/<slice>/slice.json`); Xcode's prebuild phase
  and Gradle's `preBuild` call it. Nix builds only the slices (CI) and Linux.
- **No Python.** Build, CI, tests and tools are `cargo xtask` (shell only
  where an ABI needs it). Gate `cargo xtask verify no-python`; rule
  `wawona-no-python`.
- **Apple = OS 27 SDK / Liquid Glass**; **Material 3 Expressive = Android 16+ only**.
- **iOS min OS vs SDK.** Mach-O min is iOS **15.0** on every channel, built with the iOS 27 SDK (Xcode 27 refuses lower). Never raise that floor to match a dependency (GhosttyKit 17 stays unlinked). Never downgrade the SDK. App Store IPAs do not ship a product `.dylib` (static archives; Apple `libswift*` is the exception). One ANGLE, one MoltenVK, Wawona patches. App Store / TrollStore / Sileo. Bundled clients (fastfetch, weston, and every other in-process archive) compile at 13.0 or higher and link into the 15.0 app. CMake `CMAKE_C_FLAGS` and Meson `c_args` do not apply to `.m`. Set `CMAKE_OBJC_FLAGS` and `objc_args` or clang emits `_objc_release_xN` and dyld aborts on iOS 13-15. See `docs/agent-rules/wawona-ios-min-os.md`.
- **Apple-mobile process entry.** `Darwin/Sources/Main.swift` on iOS/iPadOS/tvOS/visionOS (and macOS). Mobile uses `UIApplicationMain` (iOS 15 floor). Never leave LC_MAIN to a bundled client's C `_main` (`gbm_es2_demo`). Set `XDG_RUNTIME_DIR` to `preferredSharedRuntimeDir` before host compositor start. See `docs/agent-rules/wawona-ios-app-entry.md` and skill `wawona-ios-sim-runtime`.
- **Patched software lives in `wwn-*` repos or the catalog** (Wawona org): the
  cross-compile framework + common libraries + `wawona-pty` are in
  `wwn-toolchain`; zsh is `wwn-zsh`; graphics is `iLand`; waypipe is
  `wwn-waypipe`; uutils is `wwn-uutils-rs`. Weston, niri, foot, kmscube,
  fastfetch, phoon, neovim, store P1 wasm, and WASIX live in
  `repo.wawona.io` `catalog/{wasm,deb}/{cli,gui,lib}`. Wawona is an
  **integration layer**: one `repo-wawona-io` input, `registryFragment`
  merged over `baseRegistry`. Do not re-add the deleted port flakes.
  `wwn-toolchain` does not input the catalog. Edit a port recipe in the
  catalog, not in Wawona.
- **Weston + Niri stay real ports; optional install:** not mandatory App Store
  in-app archives. Ship as debs (jailbreak / Termux / Linux) or wasm. Keep in
  the app: compositor, Relay wasm, zsh, uutils, fastfetch. Debs must not carry
  App Store no-fork patches. See `wawona-optional-software`,
  `wawona-native-compositors`.
- **Package check before compile.** Write `LIBC`, `TEXT`, and `GPU`. Android
  Termux is Bionic, not glibc. cairo, harfbuzz, and pango are separate
  libraries. Linking cairo does not provide GLES. Skill/rule `wawona-package`.
- **In-process cairo (legacy while linked):** if Apple mobile / Android still
  force-load `weston_compositor_main`, do not call
  `cairo_debug_reset_static_data` / `cleanup_after_cairo` on nested weston
  destroy (SIGABRT). Deb weston is a separate process and does not need that
  skip. See `docs/agent-rules/wawona-inprocess-cairo.md`.
- **Nested compositor cursor:** weston/niri draw `wl_pointer`. Hide the host
  overlay on every target, including iOS Touchpad. Ignore Show Virtual Cursor
  and `NestedCompositorCursor` for compositor machines. Classify with
  `bundledAppID` then `NativeClientId`, not Swinging Bridge
  `isNestedCompositorClient`. See `docs/agent-rules/wawona-nested-compositor-cursor.md`.
- **macOS weston/niri backends:** Aqua Machines Start nests them on Wawona
  (`--backend=wayland`, `NIRI_BACKEND=nested`) or runs weston in-process on
  iLand when Display Backend is `drm`. Classic Take Over (WindowServer
  down) always uses iland userspace DRM; nested Wayland is refused. Detect
  Classic by WindowServer gone, never by leaked `WWN_MODEB_TTY`. Never
  `sudo niri`. See `wawona-compositor-backend` and
  `docs/agent-rules/wawona-compositor-backend.md`.
- **iGetty is not a machine.** Doorman PAM console + Linux framebuffer
  TTY. Machine Configuration must never list `modeb-tty` / igetty. Desktop
  Machine is weston, niri, or a KMS client on an assigned VT.
- **Graphics stays runtime-only:** iland virtualizes DRM/KMS/GBM in userland.
  Never open real `/dev/dri` or `/dev/kgsl`, forward real DRM/KMS/KGSL ioctls,
  ship kernel code, or require kernel patches. Mode B `baremetal` remains
  userland SkyLight/Mach IPC. Direct Turnip/KGSL is forbidden.
- **Patched upstreams**: query `get_patch` before assuming upstream behavior. The
  patch anchors are checked in each repo's CI (`verify-weston-ios-patches.py` in
  `repo.wawona.io` `catalog/deb/gui/weston/in-app`, `verify-zsh-ios-patches.py` in `wwn-zsh`); Wawona's own gates
  are `cargo xtask verify --list`.
- **zsh on iOS**: static `libwawona-zsh.a` (`wawona_zsh_main`) run **in-process
  on a pthread**, NO fork/exec/posix_spawn/dlopen; external commands dispatched
  in-process to uutils coreutils (safe subset owned by **wwn-uutils-rs**
  `safe-subset.txt`). NOT ios_system; multicall coreutils is macOS/Android-only.
  Apple-mobile SSH = **wwn-ssh** libssh2 (never OpenSSH / NIOSSH as product).
  Store-safe `system()` = `wawona_dispatch_inprocess`. Swift is UI only for
  these backends. Rule: `wawona-apple-mobile-mode-a-backends`. Native Shell →
  Terminal Start must wire `wwn_pty` + `wwn_term` + inject (never a
  "Native Shell starting" splash). Tip `weston_terminal_main` is fake SHM
  chrome, not the product shell. Rule/skill: `wawona-ios-native-shell`.
  Filesystem = `wawona-rootfs` (sandbox + Application Support, no chroot);
  "iOS containers" = app sandbox, not Containerization.framework. Query
  `project=ios-shell`.
- **Android Gradle JVM is JBR 21**: Android Studio and local `./gradlew` use
  the embedded JetBrains Runtime (JDK table `21`), not nixpkgs OpenJDK.
  Linux Nix uses `jetbrains.jdk-no-jcef-21`. Darwin Nix sandbox cannot
  (nixpkgs JBR is Linux-only). See `wawona-android-jbr`.
- **Store-rule asymmetry**: Apple non-macOS platforms = strict (App Store 2.5.2:
  no post-bundle executable code, no JIT, no fork/exec). Android (Play) is more
  permissive. Default to the Apple-strict answer when platform is ambiguous.
- **macOS is NEVER App Store constrained (hard rule)**: never limit any macOS
  artifact by App Store / App Review / TestFlight rules, and never "make macOS
  compliant". macOS may freely use fork/exec/posix_spawn, dlopen, JIT,
  `DYLD_INSERT_LIBRARIES` (iland Mode B dylib), SIP-gated WindowServer
  replacement, private frameworks, OpenSSH/`socat`, and the most capable native
  path. Never reuse an Apple-mobile store-safe shim on macOS when a fuller native
  path exists (e.g. macOS waypipe = native IOSurface/Mach, not the mobile
  `--socket-fds`/no-`socat` path). macOS freedoms never propagate to other Apple
  platforms; mobile store-safety never propagates onto macOS. See
  `.cursor/rules/wawona-macos-no-appstore.mdc`.
- **ASC IPA Swift Support (ITMS-90426/90429/90433):** the proven trigger is
  loose (non-framework-wrapped) non-Swift `.dylib` files under any bundle's
  `Frameworks/`. Forbidden by TN2435; ASC's validator misreads them as
  pre-ABI Swift runtime dylibs and rejects the ipa with rotating Swift
  Support errors regardless of SwiftSupport content (builds 60-120). Ship
  such libs only as `.framework` bundles (ANGLE: `libEGL.framework`/
  `libGLESv2.framework`; flat copies are simulator-only). Canonical accepted
  shape, watch or not: ABI-stable. No `SwiftSupport/`, no
  `Frameworks/libswift*` (`WAWONA_WATCH_LEGACY_SWIFT_SUPPORT=1` is the legacy
  escape hatch). Export with `method: app-store-connect` (explicit
  ExportOptions.plist; do not let gym rewrite deprecated `app-store`). Never
  re-zip `Payload/` alone. Assert before upload (`assert_no_loose_dylibs!`,
  `assert_ipa_has_swift_support!`). altool success ≠ ASC acceptance. Poll
  the ASC `buildUploads` API. See
  `.cursor/rules/wawona-asc-swift-support.mdc` and `docs/ci.md`.
- **Linux VMs only (NixOS prebuilts).** Machines kind `virtual_machine` is
  Linux on iOS / macOS / Android, OrbStack-style. Not arbitrary ISOs. Mode A
  ships **only** Wawona’s App Store-compliant runtime (Relay). Mode B adds
  Wawona’s Mode B runtime. The only engine is **Wawona Relay**
  (`github.com/Wawona/Relay`, flake input `wwn-relay`). Guests are Wayland
  into Wawona (iland), never UTM Spice / ANGLE / virgl. Never QEMU. Mode B
  iOS may use native Hypervisor.framework inside the UTM-era window
  (`wawona-relay-ios-hypervisor`); that is not HVF-via-qemu. tvOS /
  watchOS / visionOS: no VM/container kinds. See `wawona-relay`,
  `wawona-linux-vms-relay-runtime`, and `wawona-guest-wayland-iland`.
- **Mode A StaticCpu SHM tip (Simulator).** waypipe often
  `OPEN_FILE → BUFFER_DIFF → PROTOCOL`. Empty `buffers` + DIFF import =
  held-server ghost. Lab-synth guest dir = `wawona-nixos-guest-4k` (not
  `guest-4k`). AUTH + 64x625 ≠ 800x600 face. Completely complete stays 0%
  until store TF. Skill/rule `wawona-staticcpu-shm-tip`. RAG
  `staticcpu-shm-tip.md`. Graph: `Relay/docs/agentic-graph-staticcpu.md`.

## Fresh builds (hard)

Apps build in Xcode 27 and Android Studio over `cargo xtask deps get` slices,
or with `cargo xtask build <target>`; Terminal standalone is `nix run .#terminal`;
the UI-proof tip is `WAWONA_TEST_REBUILD=1` + `cargo xtask tip <platform>`. Never
`/Applications/Wawona.app`. Never host-cargo `/tmp` overlays as the ship path.
Never boot Vision Pro when the task is Wawona Terminal on macOS. Rule/skill:
`wawona-fresh-build`. Guide: `docs/compilation.md`. Query wwn-mcp first.

## Local before CI (do not burn the queue)

Gate: packages / Gate: products often sit **queued 15-40+ minutes**. When a
change can fail at eval, configure, **link**, or package, prove it **locally
first**, then push. Do not use CI to discover `ld: duplicate symbols`,
missing patch anchors, meson version floors, or `Cargo.lock` skew.

- Link / `*Ldflags` / stubs / second Rust staticlib beside niri → build the
  **affected app target** (e.g. `cargo xtask build watchos`). Parse
  or attr eval is not enough. A C dependency change: `cargo xtask deps get
  <sdk> --nix`, then the app build.
- Prefer lazy `-lfoo` + `-Wl,-u,_foo_main` after niri's `-force_load` when
  another Rust `staticlib` embeds std (waypipe precedent). Never
  double-force-load std archives.
- nixpkgs / `pkgs.*.src` / anchor patches → build the drifted package on the
  tip (`.#zsh-ios`, `.#fontconfig-android`, …).
- CalVer bumps → sync `Cargo.lock` (and any linux-ui `cargoLock` consumers)
  before push. Product builds fail closed unless `VERSION` is **today's**
  `YY.M.D` (`wawona-calver-today`, `cargo xtask verify calver`).
  Escape: `WAWONA_ALLOW_STALE_CALVER=1`.
- Nix source assembly can expand injected workspaces (for example, uutils
  coreutils) and add a dependency edge that checkout-only `cargo metadata`
  does not see. Compare the assembled source `Cargo.lock` with the vendor lock
  and build the exact Linux product derivation before pushing.

Full rule: workspace `.cursor/rules/wawona-local-before-ci.mdc`.

## Appium on GitHub runners (Mode A UI)

Mode A product UI on GH runners is **Appium 2** (`ui-appium.yml`,
`Tests/appium/`). Rule `wawona-appium-ui-gh` (alwaysApply). Skill
`wawona-appium` plus dendritic `appium` / `appium-troubleshooting` /
driver children. **If a runner UI / Appium / GUI job fails, reproduce and
fix with Appium skills.** Do not greenwash with agent-device, osascript,
or skip stubs. agent-device stays local dogfood and vphone Mode B.
Darwin catalog Wayland guests are **Colima + waypipe only**
(`cargo xtask appium colima`). Host app is **tip build + clean launch** every
time (`cargo xtask tip macos`; never `/Applications`). Rule
`wawona-test-tip-app`. Catalog green = Present `wwn.compositor.surface`
PNG after Terminal close/Focus (not Machines/Settings). Docs:
`docs/testing/appium-ui-matrix.md`, `docs/agent-rules/wawona-appium-ui-gh.md`.

## agent-device: Multi-Touch for Wayland clients

Drive local / Mode B app UI with agent-device (`../.cursor/rules/wawona-agent-device.mdc`).
Linux host without macOS: iOS Simulator via agent-sim
(`wawona-agent-sim-linux`, https://github.com/Developing-Gamer/agent-sim).
GH Mode A UI is Appium (`wawona-appium-ui-gh`).
Mode B tipa/APT on the jailbroken research VM:
`nix run github:Wawona/wwn-vphone#vphone-jb-lab` then
`agent-device packages …` (`help vphone-packages`). Rules:
`wawona-vphone-control`, `wawona-vphone-lab-recover`,
`wawona-trollstore-tipa-iteration`, `wawona-vphone-mode-b-packages`,
`wawona-vphone-lldb` (mirrors under `docs/agent-rules/`). Stuck sock:
`nohup` relaunch. Never foreground `vm launch` in an agent Shell.

Before tapping **Wayland client** content (Weston panel, nested compositors,
terminals, cubes), set **Multi-Touch**. IOS `TouchInputType=Multi-Touch`,
Android Touchpad Mode **Off**. Touchpad / virtual-pointer left-clicks often
no-op even when `press`/`click` succeed. Prefer `press` / `gesture`; do not
`click --button …` on the compositor surface. Nested niri/weston draw their
own cursor: hide the host pointer even when Touchpad / Show Virtual Cursor
is on (`wawona-nested-compositor-cursor`). Full rule:
`../.cursor/rules/wawona-agent-device-multitouch.mdc`.

## Conventions

- **Repo DAG (acyclic L0-L4; never invert):** `wwn-toolchain` (L0 substrate:
  cairo/pango/pixman/libwayland/…) → `iLand` (L1 complete graphics stack:
  iland + ANGLE/ICDs after P2) → Wawona (L4). Port recipes are
  `repo.wawona.io` `catalog/`, one `registryFragment`, not L2/L3 flakes.
  `wwn-waypipe` / `Wawona-Swinging-Bridge` / Relay are L3′ (toolchain). Never
  add a `wwn-*` or catalog flake input to `wwn-toolchain`, never put graphics
  keys in its `baseRegistry`, never make `iLand` depend on weston/kmscube/waypipe,
  and never make Wawona an input of any `wwn-*` or of the catalog. Canonical:
  `docs/wwn-repo-dag.md`; workspace rule `wawona-repo-dag`.
- Builds are Xcode, Gradle and `cargo xtask` over Nix-built dependency slices;
  see `docs/compilation.md` and `docs/2026-nix-build-system.md`.
- Don't commit secrets.
- **GitHub Sponsors.** Every `github.com/Wawona/*` repo must ship the same
  `.github/FUNDING.yml` as `Wawona/Wawona` (`github` / `ko_fi`:
  `aspauldingcode`). Copy the file when creating a repo. See
  `docs/agent-rules/wawona-github-funding.md` and rule `wawona-github-funding`.
- **Desktop / LockScreen**. MacOS + Android **planned**; iOS/iPadOS only via
  `repo.wawona.io` (website). Forbidden in App Store Apple-mobile apps (never
  mention jailbreak there). See `wawona-platform-targets`,
  `docs/iland-mode-a-b-desktop.md`.
- **Wawona Swinging Bridge**. MacOS/Android Mode A+B planned; iOS/iPadOS Mode B
  only (forbidden in store IPA). See `wawona-swinging-bridge`, `docs/swinging-bridge.md`.
- **Machines are remote only.** Primary: human-friendly **pairing** (optional
  Linux helper syncs desktop Linux → Wawona Present). Advanced: SSH + waypipe.
  No on-device VM, container, Wasm, ports, or shell/terminal-as-product.
  Rule `wawona-remote-only` / `wawona-machine-types`.
- **VM / containers / on-device Wasm / ports**. Out of the Machines pitch
  (`wawona-remote-only`). Do not reopen as Machines kinds. Historical docs may
  remain; they are not the product north star.
- **Closed wontfix.** Do not revive `nixpkgs2wasi` / `n2w` (#172-#177). Do not
  bundle UTM-SE (#33). Do not size-gate watchOS wasm (#156). Store P1 is
  `catalog/wasm` with `abi = wasi-p1`. WASIX is the same tree with `abi = wasix`. VM engine is Relay. A live
  `Wawona/nixpkgs2wasi` GitHub repo is not a flake input.
- **iOS min OS**. Phone and iPad min OS is **15.0** on every channel against
  the iPhoneOS 27 SDK. Never downgrade the SDK. One
  ANGLE, one MoltenVK, Wawona patches. App Store / TrollStore / Sileo.
  Bundled archives use that floor too. Objective-C needs its own deployment
  flag (`CMAKE_OBJC_FLAGS`, Meson `objc_args`). See
  `docs/agent-rules/wawona-ios-min-os.md` and rule `wawona-ios-min-os`.
- **Binary filenames**. GitHub Release
  `Wawona-{calver}-{platform}-{arch}.{ext}`; store uploads add `-{build}` before
  the extension (TestFlight IPA / Play AAB). product-build may keep short names
  until a ship boundary. See `docs/ci.md`, `docs/agent-rules/wawona-release-assets.md`,
  rule `wawona-release-assets`.
- Mode B **iland** dylib presence: assert with
  `cargo xtask artifact mode-b`.

## Product map (agents)

See `docs/agent-rules/wawona-product-map.md` and `docs/agent-rules/wawona-product-integration.md` (Swinging Bridge, Desktop/LockScreen, VMs, containers, Wasm Runtime. Do not conflate).
- If using XcodeBuildMCP, use the installed XcodeBuildMCP skill before calling XcodeBuildMCP tools.
