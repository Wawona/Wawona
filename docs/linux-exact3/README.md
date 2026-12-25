# Native Linux Exact 3.x checkpoint

This draft is stacked on Wawona PR #257 (40d6ff42), with Exact PR #3 pinned to 92c22d2bab434852765c6ba9c2d3f196e26440c1. It does not alter the Windows or macOS presenters. Initial historical local checks used the earlier Exact integration base 63187187 plus the first Linux patch; the newer base includes independently developed macOS/Android changes, so rerun checks before integration.

## Verified and pending

| Gate | Result |
| --- | --- |
| GTK host compilation (`cargo check --locked -p exact-linux --features providers,script --lib`) | Passed on historical combined patch |
| Native GTK host suite | 77 pass, 0 fail, 45 display tests ignored |
| Local module-schema suite | 61 pass, 0 fail, 1 ignored |
| Actual `exact check linux apps/wawona-exact3/app.contract --json` | Still rejected: unsupported Linux property `AccessibilityCurrent` (advanced past ControlSize; Dec 24) |
| Mixed provider SDK link | Not verified: generate/pin script-Provider.lock |
| Actual Wawona launch, machine session/native Wayland renderer | Not verified |
| Actual Wawona Machines/Settings/Add/Edit screenshots and interaction | Not verified |

The ordered admission failures are retained in `admission-checks.json`. Four successive blockers were resolved on the historical checkpoint. These are not a product build pass. The Exact PR contains the real native GTK search widget screenshot CI fixture; the fixture is not a product screenshot. Local AF_UNIX socket creation was denied, so no display evidence was generated here.

Next: implement genuine Linux navigation presentation and split semantics, build/link the checked worker plus native module SDK, and replace the Linux module placeholder with a real typed session adapter to Wawona's existing GTK/libadwaita renderer. Preserve real rootless Wayland client surfaces, input and resize, independent session lifecycle, CSD/SSD, and cross-platform behavior. Verify actual interactive application in light/dark and narrow/wide, with no fake frame or session states. No Nix.

## Dec 24 route presentation checkpoint

Native route sheets use the same retained scene entries as the shared engine, with the existing GTK modal container; the underlying route is visible but fenced from input. Escape dismisses the route using ordinary engine navigation. Overlay measurement and clipping plus omission of extra route padding prevent the host from asking the outer window to grow. This is an incremental native projection; interactive window-size and screenshot evidence are still not available.

- `cargo test --locked -p exact-linux --test split`: 7/7 passed.
- `cargo test --locked -p exact-linux --test desktop seeded_route_presentation_admits_only_implemented_values`: 1/1 passed.
- `cargo check --locked -p exact-linux --features providers,script --lib`: passed, two existing warnings.
- GTK desktop host unit binary compiled and run against a local Debian GTK 4.18.6 sysroot: 78 passed, 0 failed, 45 display-dependent ignored, including the native sheet projection. No display claim. Rust 1.100.1.
- `cargo build --locked -p exact-cli --bin exact`: passed. Actual Wawona product check reached ControlSize; recorded in the admission sequence. Do not whitelist without implementing that control behavior.

Remaining: native control sizing, complete SDK linkage, real session adapter and compositor frames, all actual interactive/visual gates, plus other-platform verification. Exact fork CI disabled until maintainer re-enables; normal Wawona org quality check passed on the first draft.

## Dec 24 native switch sizing checkpoint

Exact pin `92c22d2bab434852765c6ba9c2d3f196e26440c1` leaves grouped switches at stock GtkSwitch platform sizing when the compiler supplies the implicit macOS-only metric. Authored unsupported sizes still fail admission. All 119 desktop admission regression tests passed (including positive and negative sizing cases), and the CLI built successfully. The actual product check advanced to `unsupported Linux property AccessibilityCurrent`. This requires real accessibility state projection, not a whitelist. The latest check receipt is retained as `control-size-product-check.json`. No additional native UI launch, Wayland client, or display evidence is claimed.

### Candidate accessibility gate (not the product pin)

Exact Linux PR #3 candidate `9f6b4a3c98b9657d68ecc862c90c2cfb75ec030e` carries `AccessibilityCurrent` to native GTK/AccessKit descriptions without conflating it with selection or pressed state. The existing checked product pin remains unchanged until the actual Wawona Contract check and native verification pass. The isolated `Exact 3 Linux candidate: native accessibility` workflow checks the current candidate, stock GTK on a Weston virtual Wayland output, and the actual product Contract; its native-search screenshots are lab evidence only, not product screenshots or physical GPU evidence. The local cloud command environment denied `AF_UNIX` before bind, preventing a native Wayland display. No North Star proof is advanced. See the candidate's `host/linux/tests/desktop/current-item-receipt.md` for literal and dynamic regression commands and current limitations.
