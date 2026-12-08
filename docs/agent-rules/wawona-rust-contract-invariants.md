# Wawona 100% Rust + Exact Contract invariants

Cursor rule mirror: `.cursor/rules/00-wawona-rust-contract-invariants.mdc`.

# Wawona 100% Rust + Exact Contract invariants

Authority: `platforms.json` (`ALL_TARGETS` / `EXACT_HOSTS` / `SHARED_CORE`). Host-Wayland north star: `wawona-host-wayland`. Exact chrome: `wawona-exact-forced`. Dep purity: `wawona-pure-rust-appstore`.

## Target state (hard)

1. **Two-language Wawona tree.** Product source in this repo is **Rust (`.rs`)** plus **Exact Contract** (declarative Contract files consumed from sibling Exact `apps/wawona/app.contract`). Do **not** add new `.m`, `.mm`, `.swift`, `.kt`, `.java`, `.c`, `.cpp`, `.h` product sources, or a committed `.xcodeproj` / root Gradle product, inside Wawona.
2. **Platform paint vs Rust compositor (no Wawona-owned objc2).**
   - **Apple (`APPLE_TARGETS`):** lifecycle, windows, `CAMetalLayer` / Metal present live in the **Exact** host. Product crate never depends on `objc2*`, `wgpu`, or `raw-window-handle`. Present = `WWNCore*` poll. Public frameworks only in Exact. No Mode A `MAP_JIT`.
   - **Android / Wear OS:** Exact / host paint adapters; compositor stays Rust `WWNCore*` / JNI poll. No new Kotlin/Java Machines chrome in Wawona.
   - **Linux / AsteroidOS / Web / Windows:** `rustix`, smithay (`default-features = false`, `wayland_frontend` + `desktop` only), Exact host paint as gated in `platforms.json`.
3. **No C/C++ build toolchains in product graph.** Do not add `cc`, `cmake`, `bindgen`, `pkg-config`-driven `*-sys` that compile C for product artifacts. Document residuals; do not greenwash (see below).
4. **Pure-Rust orchestration.** Local tip/bundle/package/matrix gates live in `xtask/` (`cargo xtask …`). Prefer Rust over new `.py` (hard ban) or new product `.sh`. Mode B launchd / `run-modeb.sh` ABI exceptions stay labeled Mode B only; never store Mode A.

## Exact Contract + compositor ABI

5. **Chrome = Exact Contract.** Machines / Global Settings structure is Exact Contract + Rust domain (`SHARED_CORE`). Never hand SwiftUI/Compose Machines chrome as a second product UI. Never Expo RN / Tailwind / hex into Contract.
6. **Present / Wayland poll.** Compositor poll ABI stays hand-written Rust `WWNCore*` (`src/ffi/c_api.rs`) with thin host attach. No UniFFI frame callbacks. No new ObjC trampolines.
7. **Pixels stay on the GPU path.** Zero-copy / platform surface handoff (`CAMetalLayer`, `ANativeWindow` / AHB, `wl_shm` / dmabuf as allowed). Do not ship frame bitmaps through Contract JSON.

## Current debt (quarantine → delete; do not grow)

Until Exact dual-run matrix is green and quarantine deletes land:

- `Sources/WawonaApple`, `Sources/WawonaUI`, `Sources/WawonaWatch`, leftover Compose under `android/` may still compile. **No new feature work there.** Route chrome to Exact; Present glue only as needed.
- Sibling **Exact** checkout may still contain host Swift/Kotlin **paint** adapters. That is Exact, not Wawona product policy duplication.
- Residual C in the Cargo graph: smithay → `xkbcommon`; `wayland-sys` with **empty** features (types only); `kbvm` build `pkg-config` probe for `xkeyboard-config` (fallback path). Path patch: `third_party/wayland-backend` (Apple `target_vendor`). Never re-add `wayland-wf-shell`, `client_system` / `server_system`, or direct product `nix`.

## Hard rejects

- New Apple product `.m` / `.mm` / `.swift` under Wawona for Machines/Settings
- New Android product `.kt` / `.java` for Machines/Settings
- Committed product `Wawona.xcodeproj` / root Gradle as chrome authoring
- `use_system_lib` / smithay Linux `backend_*` / `renderer_gl` in store or Apple-mobile graphs
- Claiming zero-C while residuals above remain undocumented
- Growing quarantined Swift/Compose instead of Exact + Rust domain
