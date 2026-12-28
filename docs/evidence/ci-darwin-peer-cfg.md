# Darwin-only peer lookup compile gate

Base: Wawona a806fd01d8ec8bf3710bef1b50cfcd86827bf4b7 (#289).
Source: src/core/compositor.rs, accept_connections.
The only reader of peer is the macOS-gated darwin_ipc::note_client call.
The previous non-macOS branch inferred an unconstrained None, causing E0282
in actual Linux CI (WLCS run 52163994593). Gate the entire peer binding under
the same macOS condition; the macOS call remains unchanged and other systems
do not evaluate or bind peer.

## Target compiler negative and positive controls

Rust 1.100.1 (20ddd0171), aarch64-apple-darwin host. Compiled an isolated
fixture containing the exact old and amended binding and the macOS-only
consumer. The fixture's input was a UnixStream; the Darwin peer and note
functions were signatures-only stand-ins, not a real runtime test.
```text
target                      original  amended
aarch64-apple-darwin         0         0
aarch64-linux-android        1 E0282   0
aarch64-apple-ios-sim         1 E0282   0
```

Command for each fixture:
```sh
rustc +1.100.1 --edition=2024 --crate-type lib --emit metadata \
  --target "$target" "$fixture" -o "$output"
```

The old binding reproduces E0282 on two actual non-macOS compiler targets;
the guarded binding type-checks on all three. This proves the isolated
conditional typing correction only. Linux WLCS and full product/native
package builds must still run on the candidate. The separate framebuffer
dependency API and packaging blockers are not addressed here.

## Linux integration follow-up

Actual conformance workflow 52185435982 on ac9058f ran on aarch64 Linux
(Ubuntu 24.04) and x86-64 Linux (Ubuntu 26.04). Both compiled the product
and WLCS shared module without E0282, then failed at compositor startup with
`XKB database missing or malformed`. The runtime intentionally requires
`WAWONA_XKB_DATAROOT` for non-bundle lab executables; the workflow supplied
neither that variable nor an explicit xkb-data package dependency.

The workflow now installs xkb-data and derives its explicit root from the
package's actual rules/evdev path. Validation matches the runtime's directory
and rules syntax checks; no runtime fallback or reduced test battery.
Ubuntu documents xkb-data for both Noble and Resolute. YAML parsing and
`bash -n` passed locally. An isolated preflight fixture with simulated
package-list output passed the valid case and rejected missing, malformed and
ambiguous paths (exit 1 each). This is a shell preflight test, not a compositor
startup receipt. Re-run the real Linux conformance battery after publication.

## Dec 27: actual WLCS baseline and geometry candidate

Run https://github.com/Wawona/Wawona/actions/runs/52186731137
at ba1e0ddda351c6b359d848f0bc95cd81fa9a2cdc completed the full WLCS
battery on both Linux architectures. The explicit XKB database fixed startup.
Both reported 1,180 passes, 41 gtest failures and four gtest skips; strict
scorer reported 45 failures / 1,225 scored, 96.327%, exit 1. Baseline
failures are identical across architectures. In particular, the direct
stable and v6 XDG pointer and touch geometry tests report ignored window
geometry; region edge tests report coordinates off by (12, 5).

Upstream WLCS v1.8.1 display_server.h describes the position hook as
positioning the left/top of the window, and its XDG stable regression
explicitly expects surface-local coordinates (20+35, 30+12) for geometry
origin (35,12), window origin (200,280) and point (220,310).
Source: https://github.com/MirServer/wlcs/blob/v1.8.1/tests/xdg_toplevel_stable.cpp

Candidate: the compositor-managed scene now anchors the XDG geometry to
the window position, translating the buffer origin without conflating
logical placement with whether CSD/SSD pixels are cropped. Direct
subsurfaces use the actual applied crop in the same coordinate frame.
Native rootless and kiosk placement remain unchanged. No change to
the WLCS integration, scorer, thresholds, or skips.

Exact extracted helper and its four checked-in unit tests compiled and
ran with rustc 1.100.1 on arm64 macOS (exit 0, 4 passed). This is only
a mathematical regression check; full compositor compile and WLCS
comparison on both Linux architectures must still run. Do not claim a
conformance improvement before it is measured.

## Dual-architecture conformance result (691ad1fd)

[Workflow 52195295544](https://github.com/Wawona/Wawona/actions/runs/52195295544): x86_64 and aarch64 both concluded success. Raw GoogleTest: 1,221 passed, four self-tests skipped, zero actual failed tests. Existing scorer: 1,221/1,225 scored, grade A, 99.673%, conforms true (four self-test dispositions are counted as failed by the scorer). No scorer threshold or protocol gate changed. [Verification 52195207526](https://github.com/Wawona/Wawona/actions/runs/52195207526) passed all eight jobs; org quality still fails formatting and the legacy MCP shell packaging policy. These are independent gates.

## macOS first-slice bootstrap regression

Observed on arm64 macOS, Rust/Cargo 1.100.1, using two deliberately tiny standalone Cargo fixture binaries and the exact repository runner. The old `cargo xtask` command exited 1 with `native slice sidecar missing` on a clean tree; the candidate executed the exact standalone host tool before the slice exists. The product fixture and another binary named `xtask` in a different location both exited 1 when the sidecar was absent. With a nonempty fixture sidecar the product fixture executed. The host-only exception is confined to the canonical `xtask/target/debug/xtask`; the product runner remains unchanged otherwise.

The default `deps get macosx --build` now invokes the existing placeholder expansion and sidecar writer used for fetched slices; explicit `--out` staging remains relocatable for packing. An offline Cargo fixture compiled the exact existing expansion, read/write and native-link parser functions and passed a relocation/stale-sidecar/idempotence test; the same test is added to xtask. A separate actual native-link parser test rejected both unexpanded and unmanaged Homebrew paths. This is first-slice bootstrap/metadata proof, not a full source-slice build or product package pass. The existing framebuffer ABI, legacy Python MCP policy, formatting and full product gates must still pass before development merge.
