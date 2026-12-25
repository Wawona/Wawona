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

### Dec 25 current-item candidate verified (next blockers)

The new source candidate `9f6b4a3c98b9657d68ecc862c90c2cfb75ec030e` (Exact PR #3; verification receipts at `522ee2aa92ba4b4ef96654b0b7a4ff0ec66b5178`) has passed 121 Linux desktop admission tests and `cargo check --locked -p exact-linux --features providers,script,wayland-desktop --lib` against actual GTK 4.18.6/libadwaita 1.7.6. This is hostless and compiler evidence, not live native accessibility or GPU proof.

`cargo build --locked -p exact-cli --bin exact` passed in 5m55s. With esbuild 0.28.2 and TypeScript 7.0.2, actual `exact check linux <product>/app.contract --json` results were:

| Product source | Exit / next blocker | Receipt |
| --- | --- | --- |
| Existing Linux draft `df9d2e41e20b5c7ab4faf91acb1f756386db583e` | 1 / `unsupported Linux property ButtonStyle` (advances past AccessibilityCurrent) | [current-item-product-check.json](current-item-product-check.json) |
| Immutable pure Contract v43 `b62f385be385f9d72a99cf50bbeb3f2d21e26611` (tested with candidate, not repinned) | 1 / `Declare host.linux.store to use store.rs. The Linux toolchain must include a matching native adapter. Restore store.rs or install the updated toolchain.` | [v43-candidate-product-check.json](v43-candidate-product-check.json) |

The older draft deliberately declares `host.linux.store=false`; v43 contains `store.rs` but no `host.linux.store` declaration. The next shared-infrastructure step is to implement genuine native GTK button presentation for the Contract styles and the needed Linux storage adapter with behavioral parity, not strip styles or blindly disable persistence. Then rerun product admission on the migrated Contract. The candidate CLI SHA-256 was `3991be62c492feee721b6158ed41907c574d94e93002b162260830bd1b690167`; the two raw diagnostic SHA-256 values are `04f58fdb8f26bed53b39458a073b399e165e0d155f71cfda3c34c50dd1050b04` and `4fd557e3fc0a4b64aa47b307928c6080101508f3b1c5de9834a6fffcbf542e07` respectively. The product framework pin intentionally remains unchanged because neither actual product check passed. No native product launch, pixels, physical-device or North Star proof is claimed.

### Pure Contract portability diagnosis (isolated; no branch change)

The v43 authoritative data interface is `state catalogState = "" persist` plus pure app.ts routines that consume and return the serialized catalog state. The old macOS `store.rs` uses different Rust query arguments and only persists in an installed macOS bundle. It is not a valid replacement for that authoritative state model. Exact Linux's document-store adapter registry currently contains only Fieldbook; local typed views and a general arbitrary Rust query worker cannot be combined. The appropriate Linux port is a generic native XDG RootSettings adapter for Contract persistence, not a duplicate Wawona catalog or an implicit no-op store.

Two reversible isolated product admission experiments on v43 using the candidate CLI:

1. Explicit `host.linux.store=false` selects the already-authoritative app.ts provider, without disabling Contract `persist`. This advances to `Linux engine does not admit {"style.rotate": 4, "style.rotate_axis": 4}`. [Raw check](v43-script-policy-check.json).
2. The same selection plus replacing the four rotated `forward-chevron` references with existing portable `up-chevron`/`down-chevron` roles advances to `unsupported Linux property ButtonStyle`. The roles have actual GTK `go-up-symbolic`/`go-down-symbolic` and Apple role mappings. [Raw check](v43-script-symbol-policy-check.json).

The isolated staging tree's original manifest and Contract were restored after checking. Neither experiment is a product pass or a recommendation to disable persistence. The Linux product pin and PR #257 remain unchanged. A reusable XDG-backed RootSettings implementation and preservation tests must pass before selecting the script route in the actual migrated product; native GTK button presentation remains the next admission gate.

### Shared v45 convergence and Linux persisted state

Exact candidate `8159030cd04ba38f1c432d2fd25cbeebded700a4` adds generic private XDG root settings for Contract `persist`: app/development scope, typed bounded encoding, private owned file/directory modes, atomic replacement, and refusal of corrupt/shared/link files. Five actual headless persistence tests passed (including a real host mutation and fresh host reopen); GTK and direct Wayland presenter compilation passed. It does not change Wawona business logic. The current candidate `f5ee43dd6dfa7b3cdcdbc7946a1a5d163a7e2621` is a two-parent merge of that Linux revision and Exact PR #2 v45 `18f20985fd8dde5e3111e5fe5e55598e6483236e`, preserving the other revision's AppKit source/lab byte-for-byte. The shared schema and actual Linux API stock/fallback symbol mapping and glyph bake tests passed. Inherited native compile/persistence receipts remain tied to their tested source revisions; no macOS proof from this Linux environment is asserted.

Actual v45 product source `e34ef608664722a14142f451bd5a8aa126389863`, before any isolated edits, with prior then reconciled candidate CLI:

| Admission input | Exit / first observed blocker | Raw diagnostic |
| --- | --- | --- |
| Prior Linux registry | 1 / missing portable pin-slash and tag | [Prior check](v45-prior-schema-check.json) |
| Reconciled v45 registry | 1 / explicit Linux store policy needed | [Original check](v45-reconciled-original-check.json) |
| Same registry + explicit app.ts provider | 1 / 4 rotate and 4 rotate_axis unsupported properties | [Script selection](v45-reconciled-script-policy-check.json) |
| Script selection + four stock vertical roles | 1 / unsupported Linux ButtonStyle | [Portable role selection](v45-reconciled-portable-check.json) |

The four v45 rotated chevrons at 969/971 and 1358/1360 can use portable `up-chevron` and `chevron-down`. The earlier `down-chevron` remains a compatibility alias; both spellings map to stock GTK `go-down-symbolic`. Positive pin maps to an observed stock `view-pin-symbolic`; unpin/tag use actual baked portable glyphs rather than wrong icon substitutions. The clean reconciled CLI built in 12m06s; SHA-256 `9fcc6d3b747a6c10c09fe8be0e1cb36c147d56f997337ddc5c6eee3098ce30cb`. The isolated product files were restored after testing.

The product framework pin has not moved because no actual Linux product admission passed. Next native gate: genuine stock GTK ButtonStyle (`filled` and `bordered-prominent` in v45), actual provider SDK link, product launch, client pixels and input. The hosted candidate workflow now uses the immutable merged framework revision, not the product pin. No native product screenshot/physical hardware or North Star support claim is advanced.
