# AGENTS.md: Wawona

Guidance for AI agents working in this repository.

**NORTH_STAR:** Read [Wawona's North Star](NORTH_STAR.md) before planning or changing any Wawona product. It defines the shared architecture, native capability and proof requirements for ALL_TARGETS. Run `cargo xtask verify north-star`; never claim release readiness without the target release gate. Historical instructions that conflict with NORTH_STAR must be reconciled.

**Host-Wayland pivot (current north star):** one job is foreign-host Wayland
compositing. ExactUI launches Wayland apps. Own bridge (`crates/wawona-bridge`),
not waypipe-rs. No Relay/wasm product. Mac tip is nix-less. Forced Vulkan ICD
(KosmicKrisp on OS 26+, MoltenVK below); GL via Zink. Proof:
`cargo xtask proof mac-rootless` / `bench mac-present`. Gates:
`cargo xtask gate bridge|macos|ios|…`. Ship matrix:
`cargo xtask ship matrix` / `downloads-manifest` → `wawona.io/download/`
(+ `/downloads/` alias), ASC/Play via Ship: beta, jailbreak tipa/deb on
`repo.wawona.io` for the iOS/iPadOS 13-to-latest Mode B target. Canonical:
`docs/agent-rules/wawona-host-wayland.md`,
`docs/agent-rules/wawona-ship-channels.md`.

**Apple OS longevity (companion policy):** Mode B targets iOS/iPadOS 13.0 through
the latest indefinitely; Mode A retains the verified compliant store range.
Both use version-native Exact UI and identical quality gates. Read
`docs/agent-rules/wawona-apple-os-longevity.md`. Missing simulators are an
explicit proof blocker, not permission to raise the Mode B floor.

**No em dashes** (U+2014) or word-joining en dashes in docs, UI, comments, or rules. Use a period, comma, colon, or parentheses. See `docs/agent-rules/wawona-no-em-dash.md` and `.cursor/rules/wawona-no-em-dash.mdc`.

## Use WWN-MCP for knowledge

Wawona's stack (Wayland/Smithay/Weston/Niri, Apple OS 26 + Liquid Glass, Android
Material 3 Expressive, the Vulkan/OpenGL paths, the Linux DRM/KMS/EGL/GBM display
stack that iland reimplements on Apple, macOS internals (Mach-O/dyld/Mach/XNU/
launchd) for reverse-engineering, App Store / Play Store compliance) is niche and
largely post-dates model training. A retrieval MCP server, **`wwn-mcp`**
(configured in `.cursor/mcp.json` as a **stdio** command. Same host model as
other stdio knowledge tools; there is no `mcp.wawona.io`), indexes the authoritative sources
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

Exact Machines/Settings: the canonical Wawona product is
`apps/wawona-exact3/app.contract`, pinned to the Exact fork by
`exact3-integration.toml`. The sibling Exact checkout owns reusable native
host semantics, not a second Wawona Contract. Load its `AGENTS.md` +
`wawona-exact-contract` + `wawona-exact-ui-design` +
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

**No Nix.** The tree has no `flake.nix`, `flake.lock`, or `*.nix` file and
no Nix command anywhere. Slices, packaging, CI and tests are `cargo xtask`
(`deps get <sdk> [--build]`, `package appimage`, `ci wlcs-run`). Gates:
`cargo xtask verify no-nix-files no-nix-store no-nix-shell-entry`. Canonical:
`docs/agent-rules/wawona-nix-free-cargo.md`. Older rules that still say
`nix build` / `.#attr` are obsolete; use the xtask equivalent.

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
- **No product Terminal / shell CLIs.** Host-Wayland: ExactUI machine profile
  GUI + compositor + bridge. No Ghostty / zsh / uutils / fastfetch keep-set.
  Guests bring userland. Supported platforms may ship **Wawona CLI** for
  machine control only (`cargo xtask install`). Quarantine `src/term/` may
  remain unlinked until deleted.
- **Mission-critical assurance.** AI-authored code has the same gates as human
  code. Risk decides the tier. VM memory, MMU, CPU, virtio, privilege, watchdog,
  and display ownership changes require named laws tied to production Rust,
  bounded proof, an unbounded model when tractable, negative tests, and an
  explicit unproved list. Do not add Bend-2-generated C product logic. Bend 2
  laws for session, nav, clamp, SSH port, and protocol predicates live in
  `verification/bend/` and run as `cargo xtask prove bend` (checker plus
  `--verdict`). Stage 2 UI laws use that bridge: Contract action, `wawona-laws`,
  Bend model. Do not add a second navigator. The North Star gate retains accepted law names, hashes, platform IDs and alias
  memberships from the immutable PR base. Agents may add laws with proof but
  must not authorize their own law removal/rewrite or edit the gate to bypass it. Org
  tool map and navigation: `docs/verification-matrix.md`. CI check
  **Verification report** (`verify-all.yml`). Skill `wawona-formal-verification`
  plus `wawona-mission-critical`. Factor clamp/sanitize/SHM bounds into named
  helpers; do not fork a second policy to "optimize".
- **FFI**: production compositor bridge is hand-written C `WWNCore*` (`src/ffi/c_api.rs`)
  wrapped by Swift (`Sources/WawonaApple/Present/WWNCompositorBridge.swift`) / JNI (`android_jni.c`), polling
  model. Do NOT use `objc2`/`cocoa`/`jni`/`ndk` Rust crates or UniFFI callbacks.
- **Product domain vs compositor ABI.** The shared Exact 3 Contract and Rust
  data/logic own Machines, preferences, launch, validation and state. Preserve
  typed ABI boundaries for host-native services and compositor surfaces. Any
  retained UniFFI code is an existing boundary, not a second product domain.
  Generated bindings stay in `.build/` via `cargo xtask backend` where used.
- **Apple native Exact host UI.** Use reusable AppKit, UIKit and WatchKit
  presentation primitives, actual stock reference labs, official version-native
  guidance and native interaction tests. Do not create or revive a Wawona
  SwiftUI product UI (`Sources/WawonaUI`, `Sources/WawonaWatch` are historical).
  The shared Contract and Rust logic remain authoritative, including on watchOS.
- **Android and Wear OS native Exact host UI.** Follow host-native Material
  conventions and stock reference apps, with Material 3 Expressive where the
  OS supports it. Keep platform implementations in reusable Exact host
  primitives rather than a second app-specific Compose UI or state model.
- **Smithay** `0.7`, `wayland_frontend` only.
- **Historical iLand desktop experiments.** The former static runtime and
  SIP-dependent desktop-replacement recipes are retained research, not the
  current Exact UI product or Apple-mobile channel policy. Do not introduce
  injected desktop-replacement code into compliant packages. Never Take Over
  or LLDB-attach `watchdogd` on macOS 26 (SIGTRAP panic); see
  `docs/agent-rules/wawona-mode-b-watchdog-safety.md`. Historical context:
  `docs/iland-mode-a-b-desktop.md`; the current Mode B iOS/iPadOS 13+ target
  is defined by the Apple OS longevity policy above and
  `docs/agent-rules/wawona-apple-os-longevity.md`, with actual device/channel
  evidence required.
- **Rust backend is one Cargo build per slice.** `cargo xtask backend <slice>`
  builds the working tree into `.build/backend/<slice>` against the slice's
  prebuilt C libraries (`.deps/<slice>/slice.json`); Xcode's prebuild phase
  and Gradle's `preBuild` call it. `cargo xtask deps get <sdk> --build`
  produces the slices from `deps.sources.toml`.
- **No Python.** Build, CI, tests and tools are `cargo xtask` (shell only
  where an ABI needs it). Gate `cargo xtask verify no-python`; rule
  `wawona-no-python`.
- **Version-native appearance.** Use the pinned Apple OS 27 SDK, with Liquid
  Glass only on versions that provide it; Material 3 Expressive only where
  Android/Wear OS provides it. Do not imitate newer OS controls on older OSes.
- **iOS min OS vs SDK.** Mode B targets iOS / iPadOS **13.0 through latest**.
  Mode A retains the verified compliant store range. Build with the iOS 27 SDK. The Rust slices are at 13.0; the Exact iOS host still pins 17.0 (open gap, see the min-os doc). Never raise a floor to match a dependency (GhosttyKit 17 stays unlinked). Never downgrade the SDK. App Store IPAs do not ship a product `.dylib` (static archives; Apple `libswift*` is the exception). One ANGLE, one MoltenVK, Wawona patches. App Store / TrollStore / Sileo. No product shell CLI archives in the keep-set. CMake `CMAKE_C_FLAGS` and Meson `c_args` do not apply to `.m`. Set `CMAKE_OBJC_FLAGS` and `objc_args` or clang emits `_objc_release_xN` and dyld aborts on iOS 13-15. See `docs/agent-rules/wawona-ios-min-os.md`.
- **Apple-mobile process entry.** Use the pinned Exact native Apple host and
  its version-appropriate process entry; do not replace it with a SwiftUI `App`
  or revive the historical `Darwin/Sources/Main.swift` as a second entry. Never leave LC_MAIN to a bundled client's C `_main` (`gbm_es2_demo`). Set `XDG_RUNTIME_DIR` to `preferredSharedRuntimeDir` before host compositor start. See `docs/agent-rules/wawona-ios-app-entry.md` and skill `wawona-ios-sim-runtime`.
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
- **No bundled Wayland clients or compositors.** Wawona ships no weston,
  weston clients, niri, foot, fuzzel, kmscube, or demos, and no C compositor
  code. Clients and nested compositors run on a guest and attach over the
  bridge. Keep in the app: compositor + ExactUI machine-profile GUI + bridge.
  No Terminal / shell / fastfetch keep-set. See `wawona-optional-software`,
  `wawona-native-compositors`, `wawona-host-wayland`.
- **Package check before compile.** Write `LIBC`, `TEXT`, and `GPU`. Android
  Termux is Bionic, not glibc. cairo, harfbuzz, and pango are separate
  libraries. Linking cairo does not provide GLES. Skill/rule `wawona-package`.
- **Nested compositor cursor:** weston/niri draw `wl_pointer`. Hide the host
  overlay on every target, including iOS Touchpad. Ignore Show Virtual Cursor
  and `NestedCompositorCursor` for compositor machines. Classify with
  `bundledAppID` then `NativeClientId`, not Swinging Bridge
  `isNestedCompositorClient`. See `docs/agent-rules/wawona-nested-compositor-cursor.md`.
- **Historical macOS desktop experiments.** Older Weston/Niri Take Over,
  iLand DRM, iGetty and `modeb-tty` recipes describe research, not active
  Machines kinds or required native UI. Do not bundle Weston/Niri or require
  desktop replacement for a client session. Do not invoke `sudo niri`.
- **Graphics stays runtime-only.** Do not forward raw DRM/KMS/KGSL ioctls,
  ship kernel code, require kernel patches, or assume access to physical
  device nodes. The old macOS `baremetal` SkyLight/Mach IPC and iLand
  experiments are archival; they are not Mode B iOS/iPadOS requirements.
  Native graphics adapters must be capability-verified and channel-appropriate.
- **Patched upstreams**: query `get_patch` before assuming upstream behavior. The
  patch anchors are checked in each repo's CI (`verify-weston-ios-patches.py` in
  `repo.wawona.io` `catalog/deb/gui/weston/in-app`, `verify-zsh-ios-patches.py` in `wwn-zsh`); Wawona's own gates
  are `cargo xtask verify --list`.
- **Historical Apple-mobile shell and SSH backends.** The old zsh/uutils,
  native-shell and `wwn-ssh`/libssh2 recipes are archival and not required
  by the Exact 3 product. Do not restore the archived `wwn-ssh` repository.
  The internal Russh transport has a separate draft Wawona bridge lane
  (#293); integration and runtime qualification remain
  open. Use the currently verified, channel-compliant bridge path until
  that transition is proven. Apple-mobile store restrictions still apply:
  no post-bundle executable code, JIT, or prohibited child-process paths.
  No shell, terminal, or on-device guest runtime is a required Machines UI.
- **Android Gradle JVM is JBR 21**: Android Studio and local `./gradlew` use
  the embedded JetBrains Runtime (JDK table `21`). See `wawona-android-jbr`.
- **Store-rule asymmetry**: Apple non-macOS platforms = strict (App Store 2.5.2:
  no post-bundle executable code, no JIT, no fork/exec). Android (Play) is more
  permissive. Default to the Apple-strict answer when platform is ambiguous.
- **macOS direct-distribution capability.** Do not impose Apple-mobile store
  limitations on a macOS direct-distribution artifact. Use its genuine native
  APIs and documented capabilities, with the actual distribution channel's
  security and review requirements. Historical SIP-dependent injection,
  WindowServer replacement and private-framework experiments are archival,
  not active product requirements or permission to bypass security.
  Never propagate macOS-only capabilities to another Apple platform.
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
- **Historical guest/VM experiments are not product requirements.** Wawona
  is a rootless host Wayland compositor with remote or permitted native clients.
  Do not revive Relay, bundled VMs, on-device containers, or old guest-runtime
  recipes as a dependency of Machines or the shared Exact UI. Preserve old
  evidence as historical research; verify current product capabilities directly.

## Fresh builds (hard)

Apps build in Xcode 27 and Android Studio over `cargo xtask deps get` slices,
or with `cargo xtask build <target>`; the UI-proof tip is
`WAWONA_TEST_REBUILD=1` + `cargo xtask tip <platform>`. Never
`/Applications/Wawona.app`. Never host-cargo `/tmp` overlays as the ship path.
Rule/skill: `wawona-fresh-build`. Guide: `docs/compilation.md`. Query wwn-mcp first.

## Local before CI (do not burn the queue)

Gate: packages / Gate: products often sit **queued 15-40+ minutes**. When a
change can fail at eval, configure, **link**, or package, prove it **locally
first**, then push. Do not use CI to discover `ld: duplicate symbols`,
missing patch anchors, meson version floors, or `Cargo.lock` skew.

- Link / `*Ldflags` / stubs / second Rust staticlib beside niri → build the
  **affected app target** (e.g. `cargo xtask build watchos`). Parse
  is not enough. A C dependency change: `cargo xtask deps get <sdk> --build`,
  then the app build.
- Prefer lazy `-lfoo` + `-Wl,-u,_foo_main` after niri's `-force_load` when
  another Rust `staticlib` embeds std (waypipe precedent). Never
  double-force-load std archives.
- `deps.sources.toml` pins / anchor patches → rebuild that slice with
  `cargo xtask deps get <sdk> --build`.
- CalVer bumps → sync `Cargo.lock` (and any linux-ui `cargoLock` consumers)
  before push. Product builds fail closed unless `VERSION` is **today's**
  `YY.M.D` (`wawona-calver-today`, `cargo xtask verify calver`).
  Escape: `WAWONA_ALLOW_STALE_CALVER=1`.
- Injected workspaces (for example, uutils coreutils) can add a dependency
  edge that checkout-only `cargo metadata` does not see. Build the Linux
  product (`cargo xtask package appimage`) before pushing.

Full rule: workspace `.cursor/rules/wawona-local-before-ci.mdc`.

## Appium on GitHub runners (Mode A UI)

Use real native host automation and stock reference labs appropriate to the
pinned Exact host: XCUITest/actual simulators, AppKit native lab, UIA, GTK
AT-SPI, Android native emulator automation and real browser DOM as applicable.
Retained Appium recipes are historical unless verified against the current
Exact product. Do not infer native UI correctness from a compositor screenshot,
or claim Wayland proof from a UI launch. Require separate Machines/Settings,
interaction, accessibility, client frame and lifecycle gates. Reproduce failed
native checks; do not substitute fake screenshots or skip stubs.

## agent-device: Multi-Touch for Wayland clients

Drive local / Mode B app UI with agent-device (`../.cursor/rules/wawona-agent-device.mdc`).
Linux host without macOS: iOS Simulator via agent-sim
(`wawona-agent-sim-linux`, https://github.com/Developing-Gamer/agent-sim).
GH Mode A UI uses the current target-specific native Exact verification lane.
Mode B tipa/APT on an authorized jailbroken research device requires its
verified, non-Nix toolchain and explicit capability evidence. If unavailable,
record the blocker without raising the 13.0 floor. Historical lab recipes
are not current product build commands. Rules:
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
- Builds are Xcode, Gradle and `cargo xtask` over xtask-built dependency
  slices; see `docs/compilation.md`. No Nix (`wawona-nix-free-cargo`).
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
  Linux helper syncs desktop Linux → Wawona Present). Advanced: SSH and the
  Wawona bridge; the internal Russh transition remains unqualified.
  No on-device VM, container, Wasm, ports, or shell/terminal-as-product.
  Rule `wawona-remote-only` / `wawona-machine-types`.
- **VM / containers / on-device Wasm / ports**. Out of the Machines pitch
  (`wawona-remote-only`). Do not reopen as Machines kinds. Historical docs may
  remain; they are not the product north star.
- **Closed wontfix.** Do not revive `nixpkgs2wasi` / `n2w` (#172-#177). Do not
  bundle UTM-SE (#33). Do not size-gate watchOS wasm (#156). Historical Store P1, WASIX and Relay experiments are not product dependencies.
  Do not restore removed Nix or Wasm packaging inputs.
- **iOS min OS**. Mode B targets phone and iPad **13.0 through latest**;
  Mode A retains the verified compliant store range against the iPhoneOS 27 SDK. Never downgrade the SDK. One
  ANGLE, one MoltenVK, Wawona patches. App Store / TrollStore / Sileo.
  Bundled archives use that floor too. Objective-C needs its own deployment
  flag (`CMAKE_OBJC_FLAGS`, Meson `objc_args`). See
  `docs/agent-rules/wawona-ios-min-os.md` and rule `wawona-ios-min-os`.
- **Binary filenames**. GitHub Release
  `Wawona-{calver}-{platform}-{arch}.{ext}`; store uploads add `-{build}` before
  the extension (TestFlight IPA / Play AAB). product-build may keep short names
  until a ship boundary. See `docs/ci.md`, `docs/agent-rules/wawona-release-assets.md`,
  rule `wawona-release-assets`.
- Mode B release evidence: qualify the actual target OS, package/channel,
  native Exact UI and Wayland behavior; missing simulator or device coverage
  is a blocker, never an excuse to raise the 13.0 floor. The old macOS iLand
  dylib assertion was specific to an archival desktop-replacement artifact,
  not the Apple-mobile Mode B release gate.

## Product map (agents)

Use `NORTH_STAR.md`, `platforms.json`, `exact3-integration.toml` and
`apps/wawona-exact3/app.contract` as the current product map. Older
`docs/agent-rules/wawona-product-map.md` and
`docs/agent-rules/wawona-product-integration.md` describe historical or
exploratory Swinging Bridge, Desktop/LockScreen, VM, container and Wasm work.
Those documents do not authorize new product dependencies or Machines kinds.
- If using XcodeBuildMCP, use the installed XcodeBuildMCP skill before calling XcodeBuildMCP tools.
