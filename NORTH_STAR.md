# Wawona's North Star

**NORTH_STAR** is the canonical engineering standard for every Wawona organization repository. **ALL_TARGETS** is the complete platform scope, defined in [platforms.json](platforms.json), not the machines available to an agent. Say "Follow Wawona's North Star for ALL_TARGETS" to invoke these requirements. Subordinate design documents, issue reports and historical recipes must not override this standard.

## Mission

Deliver a premium, production-grade, rootless Wayland compositor on every major device and operating system. One shared portable Rust protocol and compositor core, one shared Exact UI 3 Contract for product UI, and genuine host-native implementations. The goal is native Wayland integration, not another VM, remote desktop viewer, browser-like shell, or separate clone for each OS. External guests and transport may supply Wayland clients; they are not the compositor or a required product VM.

Two tracks converge independently:

1. **Exact UI 3:** shared declarative interface, navigation, actions, state and domain; reusable Exact native primitives for platform layouts, typography, symbols, controls, window chrome, accessibility and interaction. Native presenter internals may use host layout and rendering APIs. They must not duplicate product state or replace Contract with app-specific renderers. Web uses the real DOM; no WebView or JavaScript UI bridge on native hosts. No product-specific use of compositor surfaces for ordinary UI.
2. **Rust Wayland core:** shared protocol semantics, validation, lifecycle, version negotiation and state; typed host-native API/ABI adapters for actual surfaces, input, graphics, desktop integration and platform services. Prefer shared Rust implementation at the lowest appropriate layer, preserve upstream backends and pay for genuine capabilities only. No Nix, fake stubs, silent fallback, invented frame data or platform-specific copies of the same protocol logic.

## Capability-driven, not OS-name-driven

A device is a capability vector: output count/scale/orientation, window and scene model, input devices, focus/navigation, graphics APIs, memory and power, permissions, distribution restrictions, accessibility and available host services. Detect and negotiate at runtime; validate the OS/SDK and hardware combination before claiming support. Defaults are design targets, not assertions about every hardware model. Consider connected peripherals, detachable displays, desktop modes, foldables, and changes during a session.

| Target | Native experience and acceptance focus |
| --- | --- |
| macOS | AppKit native chrome and independent rootless client windows, focus/stacking, resize, fullscreen and Spaces/task management where available. Negotiate CSD/SSD correctly; pointer/keyboard plus touch if the hardware/API provides it. System bell maps to the host bell API. |
| Windows | Real Win32/native Windows presentation and desktop integration, per-client windows, DPI, focus and taskbar, Win32 IME and accessible controls. Test CSD/SSD negotiation, independent closing, sizing and native graphics paths. |
| Linux | Stock GTK/libadwaita where appropriate, native desktop/WM integration on both Wayland and X11 where supported. Rootless toplevels, CSD/SSD, input and output capability negotiation; comparable desktop behavior to Windows/macOS without copying their UI. |
| iOS | Native UIKit system-managed scenes, safe areas, touch, software keyboard, text/IME, suspension and memory pressure. Client-drawn content is distinct from native OS window chrome; never impersonate or override system task switcher/window management. |
| iPadOS | Native adaptive/resizeable scene experience, optional external displays, keyboard/pointer/touch and system multitasking where permitted; no fabricated control of system chrome. |
| iPhone Duo | Planned foldable iOS experience. Native adaptive size classes, safe and reserved regions, inner/outer displays, vertical bars and Split View. Preserve active client/session state across fold/unfold, rotation and window resize. |
| Android | Native Android presentation, system surfaces/window management; actual touch, keyboard/IME, optional pointer and desktop/foldable modes. Wayland client-drawn content must not claim control of SurfaceFlinger or OS window chrome. |
| Android foldables | Planned native adaptive UI using WindowManager folding features, posture, hinge/occlusion and window metrics. Preserve client session, state, input and render resources across folding, unfolding or recreation. |
| Android XR | Planned native adaptive 2D panels first; spatial placement/input only when the host supports it and evidence demonstrates it. Respect device-specific headset, glasses, companion-host and permission differences. |
| Web | Real DOM controls and accessible browser focus/input; bounded client surface rendering and explicitly supported graphics/transport capabilities. Browser tab/window permissions remain authoritative. |
| visionOS | Native spatial scenes, gaze/gesture/focus and optional paired input. Respect system window placement and spatial constraints; distinguish 2D client surfaces from spatial features. |
| tvOS | Native focus engine, remote/D-pad and optional accessories; one primary display is the normal use case. Test focus transitions, selection, back, text entry, readability at viewing distance and safe output. |
| watchOS | Native watch controls, touch/crown, compact display, power/memory budget. Keyboard/pointer only when truly offered. A useful constrained workflow, not desktop chrome reduced to watch size. |
| Wear OS | Native wearable controls, touch/rotary input if supported, compact/round layouts, power and lifecycle constraints. |
| AsteroidOS | Native platform UI and display/input integration where supported. Prove device-specific touch, shape, focus, rendering and power behavior. |
| CarPlay | Approved template/category and driver-safe interaction only. Probe input capabilities (touch, rotary, voice, steering controls) rather than assuming single-touch or arbitrary rendering. No arbitrary Wayland session unless explicitly allowed and verified. |
| Android Auto | Approved automotive templates/categories and driver-safe input; respect projection and host restrictions. No arbitrary client surfaces absent an allowed, verified path. |
| External display | Cross-platform device capability, not an Apple-only OS target. Verify mirror versus extended, attach/detach, modes/scales/refresh, focus routing and native window placement per host. |

On Apple mobile and Android, CSD protocol handling and client content may be possible without authority over OS-owned window decoration. Do not advertise desktop-style custom chrome just because a client can draw it. TV and watch inputs, output count, desktop environments and GPU capabilities must be evidenced on the actual hardware and supported OS/API, not assumed from a platform name.


### External displays and foldables: host comparisons

- **iPhone** ordinarily mirrors or presents noninteractive secondary UIKit scene content. **Compatible iPads** can present interactive extended-display application scenes, subject to hardware, system window management and peripheral support ([Apple UIKit guidance](https://developer.apple.com/documentation/technotes/tn3187-migrating-to-the-uikit-scene-based-life-cycle)).
- **Android** supports external desktop sessions on compatible Android 16 QPR3 phones and multi-display desktop extension on eligible tablets. Use the actual window/display metrics, handle activity/scene lifecycle changes and test input focus, not a hardcoded model ([Android connected displays](https://developer.android.com/develop/adaptive-apps/guides/support-connected-displays)).
- **macOS, Windows, Linux and web** each need separate native output routing, permissions, resize, refresh, scaling and focus proof. The existing `apple/ios` external-display adapter field is not a limit on the product's intended scope.
- **FOLDABLE_TARGETS** includes iPhone Duo and Android foldables as planned device classes. Apple's [iPhone Duo guidance](https://developer.apple.com/iphone-duo/prepare/) uses adaptive size classes, bounds and safe regions; Android's [fold-aware UI guidance](https://developer.android.com/develop/adaptive-apps/guides/foldables/make-your-app-fold-aware) provides posture and hinge/occlusion capabilities. Test continuity of the active Wayland client/session, input focus, buffers and layout through open/closed/half-folded states, orientation and split-window changes.
- **SPATIAL_TARGETS** includes visionOS and planned Android XR. Android XR's [official developer guidance](https://developer.android.com/develop/xr/) distinguishes adaptive 2D apps from spatial experiences and device-specific input; do not infer production support from a compatible base Android app.

These are host capabilities from platform documentation, not Wawona runtime proof. All new targets remain planned until the North Star ledger contains actual device-profile evidence.

## Native protocol mapping

For every interface/version in the generated [protocol registry](docs/protocol-status.md) and each ALL_TARGETS device profile, record one mapping: native (a genuine equivalent), adapted (a documented semantic-preserving host-specific implementation), unavailable (a verified limitation or policy), or unknown. Keep mapping separate from verification status. Prefer the highest serviceable interface version and negotiate older versions normally. A missing permission, unsupported hardware or forbidden capability must reduce advertised support, not create a success-returning no-op.

Example: `xdg_system_bell_v1` is handled by the Rust core. On macOS, map supported requests to a real system bell API and verify the host effect, not a log statement; test invalid/unsupported requests too. Other hosts may map to an allowed native feedback primitive only if the protocol semantics are preserved. If no suitable service exists, record the limitation and verify correct non-advertisement or protocol-defined failure. Do the same for CSD/SSD, xdg-shell/popup, input/seat, output management, clipboard, drag/drop, text input/IME, activation, presentation timing and graphics buffer import.

The [protocol compatibility policy](docs/PROTOCOLS.md) and its proofs remain required. A catalog row, version constant, compiled handler, screenshot, emulator launch, synthetic shim, or successful buffer upload alone does not establish native protocol behavior.

## Production-quality acceptance

Every implementation and release must produce actual, falsifiable evidence. The required gates are enumerated in [north-star-policy.json](docs/compliance/north-star-policy.json), with evidence in [north-star-evidence.json](docs/compliance/north-star-evidence.json). Gate scope: Contract and native host build, linked product/package, launch, independent visual and interaction review, real rootless client pixels, supported protocol behavior, CPU/SHM and GPU import paths where applicable, native lifecycle and desktop/scene integration, accessibility, security/distribution compliance, performance, reproducibility, and regressions. Do not replace genuine GPU proof with CPU copies, or conflate launch and interaction.

- Test real clients on real native surfaces. Test resize, focus, stacking, close/reopen, frame freshness, input and interactivity, suspend/resume and recovery. Prove advertised globals, negotiate supported versions and verify requests/events/negative cases. Include at least two independent client/toolkit consumers of shared changes where possible.
- Capture product screenshots (not labs alone) in matched light/dark themes and relevant narrow/wide/device sizes. Compare to platform references; independently grade visual fidelity and behavior. Target 90/100 minimum with no functional regression, not self-graded screenshots.
- Benchmark cold first pixel, input-to-present latency, frame pacing, memory and CPU/GPU cost against the same workload and pinned baseline. Report environment, warm/cold conditions, sample count, median/tail and regression budget. Screen refresh, simulator and physical device are different evidence.
- Prove permissions and policy, use supported APIs, reject unavailable capabilities gracefully, protect client/session data. Test no-crash, error recovery and cleanup.
- Record Wawona/Exact pins, target, actual device/architecture, OS/SDK, commands, expected and observed outcomes, exit codes, artifact hashes, and immutable run/source links. Do not pass a gate from a different host's success. A failed, blocked, or untested gate remains visible.
- Report a complete ALL_TARGETS impact matrix on cross-platform changes, including planned/blocked/not applicable. No silent omissions. Shared infrastructure first; no unrelated refactors. Do not self-grade or declare convergence until all requested gates have objective evidence.

## Enforce and publish

Run the automated North Star check:

```sh
cargo run --manifest-path verification/north-star/Cargo.toml -- .
cargo test --manifest-path verification/north-star/Cargo.toml
cargo xtask verify north-star
# Deliberately stricter: refuse a production-readiness claim for a named target
cargo run --manifest-path verification/north-star/Cargo.toml -- . --release macos
```

The check validates policy coverage against ALL_TARGETS, status consistency, evidence hashes, and release-readiness completeness. The normal check can pass with unknown evidence; it is **not** runtime certification. Release mode requires each required gate and every catalog protocol to have a verified native/adapted result or an evidenced unavailable protocol where allowed. It does not replace actual host tests, CI, independent inspection or security review. Every support claim should point back to the artifact. The [public platform support atlas](https://wawona.io/support/) publishes reviewed evidence, not speculative status. Open PRs are development evidence, not release claims.

All Wawona organization repos and agents should reference this canonical document rather than duplicate it. If there is a conflict, follow NORTH_STAR and ALL_TARGETS, cite the conflicting source and fix the drift. Never broaden a claim to cover an entire platform, release or protocol just because one test passed.

### Evidence ledger format

A claim is keyed by `target`, `profile` (specific device/OS/capability configuration), and `subject` (gate ID or `protocol:<interface>`). `status` is verified, unavailable, partial, blocked, not_run or unknown. Every row carries a precise `note`. A protocol row also requires the catalog `version` (string) and a `mapping` of native, adapted, unavailable or unknown.

Verified/unavailable claims require `wawona_sha`, `exact_sha`, `device`, `os`, `arch`, `sdk`, `command`, `expected`, `observed`, `exit_code: 0`, `source_url`, and one or more `artifacts` with `path` under `docs/evidence/` and `sha256`. Public proof artifacts must be sanitized of secrets/private data before commit. For protocols, `advertisement_verified: true` requires the actual registry check (and correct absence or failure where unavailable). Verified protocol behavior additionally requires `behavior_verified: true`. Unavailability requires an authoritative `limitation_source` and `negative_test_verified: true`. For a verified protocol, a verified protocol_advertisement gate, or an unavailable protocol claim, include `registry_receipt: {path, sha256}`: a local hashed JSON capture carrying the matching six pin/device fields, `target`, `profile`, and `advertised` (interface name to positive advertised version). The checker rejects unexpected globals, oversold versions, unavailable interfaces still advertised, and mismatched device/revision captures. Verified protocol rows also require numeric `tested_version` equal to the actual advertised version; show the verified version separately from the shared catalog version. Release profiles must use the same registry capture for all protocol rows. These fields describe observed test results, not permission to set booleans without running tests.

An optional `release_targets` entry identifies a tested target/profile and identical six pin/device fields. The release gate checks every required subject and exact catalog interface for that profile. Only explicitly conditional gates may be proved unavailable. No production claims for untested device profiles, and never claim arbitrary compositor surfaces on vehicle-template profiles. The initial empty ledger intentionally declines all release claims. Historical atlas observations remain separately labeled development evidence until migrated with these proof receipts.

The public treemap and protocol catalog must derive platform scope and these mapping labels from the pinned policy and consume verified ledger records only after the gate passes. The atlas may preserve older independently reviewed development evidence with provenance and a clearly older status, but must not silently upgrade it to North Star verification. Missing device results remain unknown. For conflicts or multiple device profiles, display the individual conditions and evidence; never extrapolate a green platform-wide cell.
