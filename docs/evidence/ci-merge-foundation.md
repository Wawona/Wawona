# Shared CI foundation repair (Dec 28, 2026)

Base: Wawona #292 `050180b47a6364090dda8106c7e3ee12c198ea4e`, stacked on #289. The base lacks `exact3-integration.toml` and `apps/wawona-exact3`; it cannot establish current Exact 3 product proof. No base/protected branch modified.

## Root causes from hosted jobs

- `161491617179` (`Gate: host-Wayland`, bridge + proof macOS): the moving Exact `master` checkout stopped carrying the historical `exact/apps/wawona`; `rsync` exit 23, followed by missing `WAWONA_APP_PATH`. This was not a Wayland failure. The revised job admits the **committed Wawona product and full Exact framework pin** before checking out Exact or building native dependencies. The macOS tip builds it with the pinned Exact 3 source CLI, staging the immutable product tree inside the framework's apps directory so its data/logic relative dependencies resolve. No Exact 2 fallback in hosted proof. The base remains deliberately blocked until product-source convergence.
- `161491733357` (`Rust formatting`): own Rust source needed formatting, plus `cargo fmt --all` traversed the unrelated framebuffer dependency, and the job substituted fake files for genuine Terminal source symlinks. The repaired workflow provisions real source and checks precisely the complete *owned* Cargo workspace member set (including implicit members), not another repository's path dependencies. Only four linked external source files are excluded by name from formatting; ordinary product sources remain checked. The borrowed source is not rewritten.
- The standalone xtask tests previously embedded laptop `.deps/macosx/slice.json`, required historical dynamic library install names and mutated loader sidecars in the shared workspace; a clean runner could not compile/run this test suite. Hermetic parser/writer tests now use committed metadata and isolated fixtures. Real native slice validation remains a mandatory separate macOS package step after `deps get macosx --build`.
- `161491617239`: existing `scripts/install-wwn-mcp.sh` and `scripts/wwn-mcp` perform genuine Python-based developer tooling; the no-Python gate correctly remains red. These are not disguised, renamed, stubbed, or removed in this patch. Rust-native functional migration is a separate prerequisite to that gate.

## Source-only dependency and runtime data proof

- `setup-workspace-source` fetched real `framebuffer-replace` commit `5ae418aafcb011153f3fdefa19e8cc741f1918b7` into the prescribed sibling path. Both dev-dependency manifests exist; HEAD matched and status was clean. `cargo metadata --offline --locked --no-deps --format-version 1` enumerated `wawona`, `wawona-bridge`, `wawona-laws`. A clean `cargo xtask deps get src` fetched and checked the real lock slice SHA-256 `b36ec1858de0669a0c374d644d17e229a3141665bbec35670856866e13ed9282` from the registry, and all imported Terminal symlinks resolved.
- `cargo xtask deps get macosx --build` produced the actual arm64 `libxkbcommon.a` and a one-library source slice; the old multi-library/laptop Nix assertion did not apply. The new XKB runtime database is pinned data from Debian `xkb-data_2.42-1_all.deb` (BSD ar/tar extraction only; neither installed nor executed). Published checksum from <https://packages.debian.org/trixie/all/xkb-data/download> equals downloaded SHA-256 `196ff18533382f64e057ea49df2bb486bd4275a4cc0917361edb560b8756dada`. Upstream source tar does not ship generated `rules/evdev`; the data archive does. The full XKB tree, its copyright/license, and source hash are staged; the recipe pin contributes to the slice identity. Only the XKB tree and copyright are extracted.
- `cargo test --locked native_link_tests::live_macosx_source_slice_matches_native_link -- --ignored --exact` passed on this Mac. It verifies actual archive signature/member list and arm64 architecture, metadata/loader sidecar agreement, and **links and runs** a real C keymap test using the bundled XKB database (no host include path; US `AC01` resolves to `a`).

## Verification

- Actual owned workspace `cargo fmt --package wawona --package wawona-bridge --package wawona-laws -- --check`: passed. No changed framebuffer or fetched source files.
- Standalone xtask `cargo test --locked --offline`: 46 passed, 2 intentionally separately invoked real-resource tests ignored; integration tests 3 passed. Both separate ignored tests were executed successfully on this Mac.
- Base `cargo xtask exact-source-pin`: exited nonzero with explicit missing handoff diagnostic; not allowed to fetch a moving framework branch or accept a substitute app.
- Explicit real source admission (`WAWONA_EXACT_ADMISSION_PRODUCT` and `WAWONA_EXACT_ADMISSION_FRAMEWORK` into detached clean sparse worktrees): product `323e19d1ba4ff41b5faf3241a78ca85f199f0e7d` (#257), product tree `0499825b41e5dec65e8cf75b7c256d38d288c884`, framework pin actually recorded by *that product* `bcbc6b83ea8efe70fb3832fdf91ab2253826474b`. Test passed; wrong checkout and malformed/wrong product pins refused; archive contains actual app, manifest, module contract. This admits source only, not a native app or runtime claim. The framework pin used in this source test is the manifest pin, not an independent later receipt's claim.
- `git diff --check`, shell syntax and YAML parse passed locally.

## Still required

No hosted check was dispatched from this unpushed candidate. Product pin/ABI and actual macOS link, native Start/Wayland present, smoke and ship preflight must be re-run on the *single integrated product+core* candidate after shared sources land. The new macOS builder is not independently qualified against a merged product; the base does not contain that product. Old Apple/Android/UI/ship lanes still have their own migration gates and are not silently accepted. The no-Python gate remains genuinely red until functional WWN-MCP migration. No support/release claim, production deployment, self-grade or merge.

## Independent review follow-up

- Fixed both literal fixture includes to `Tests/fixtures/native-slice-lib-dirs-regression.json`. The case-sensitive Git index check passes, even on a case-insensitive host: exactly spelled path present, lowercase path absent. All literal tracked Rust include paths were audited against the index, not filesystem existence. The standalone xtask test suite now has 48 passing unit tests plus 3 integration tests; the 2 explicit real-resource tests passed when invoked with actual immutable product/framework and native slice resources.
- The macOS full Exact 3 builder owns source-slice preparation and always revalidates the package recipe, static archive SHA-256, and required header/pkgconfig presence; the cache key includes `deps.sources.toml` the builder source and overlay files. Package recipe IDs also include exact overlay names and contents. A positive cached rebuild reused the valid archive; an isolated deliberately corrupted cached archive was rejected and rebuilt to the original digest `34070dabd4215fecedc6591e8ae03fe417e3116045c63d965c9cfc2a61cb8cbe`. XKB data is re-extracted from the checksum-verified archive. Quick, UI-only, and live macOS modes are explicitly unsupported for an admitted Exact 3 handoff, not silently downgraded to Exact 2 or full rebuild. Non-Exact 3 local routes remain unchanged.
- `cargo xtask deps xkb-data` stages the same pinned architecture-independent complete database in `.deps/xkb-data` on the runner. Both Linux and macOS package jobs now invoke it before root Cargo tests. XKB tests require the exact committed source SHA and use isolated temporary copies; no workstation path or ignored test. The staging command uses standard `ar`, `tar`, and `cp` (available on Ubuntu and macOS), and the actual data bundle extraction and copy were exercised on macOS. A real native C probe using the freshly linked static XKB archive verified US/DE/FR/Dvorak keysyms, mutating US AD01 changes q to w, and deleting US symbols causes compilation rejection. This is not itself the Rust-product test suite or Ubuntu execution.
- Pinned Rust `1.101.0-nightly (7189d39d9c)` / rustfmt `1.11.0-nightly`: rustfmt reports the four ignore entries as active in current configuration; owned workspace format and bootstrap script both passed again.

The root Rust XKB product suite was launched against the real source and native slices with two Cargo jobs in this isolated worktree; its result is a separate receipt and remains unclaimed in this commit until compilation/execution completes. Native Linux hosted validation remains outstanding.

## Framebuffer compatibility and native boundary qualification

The first genuine public framebuffer pin `5ae418aafcb011153f3fdefa19e8cc741f1918b7`
was insufficient: the root Rust product tests failed to compile (22 missing
API/type errors, including `TestOutput`, `ComposedOutput`, and the pool
ownership functions). The clean committed local framebuffer head
`6643b84073c175f4d3688a3616ae4f5fcd4eb480`, 13 commits ahead of that public
base, contained the real APIs but was itself unpublished. Its full history
includes unrelated iOS/archival/binary changes and was not pushed or copied.

The dependency source-only candidate starts from the public base and carries
the seven relevant code files (byte-identical source, explicit provenance) at
`c5e6b4f4aaecff571dfa4814c83f72b23b367b34`. Default parallel testing exposed
a singleton pool teardown race; independent review also found unsafe raw
pointer and unchecked buffer layout/size boundaries. Hardened commits
`0c6f227c42c9605dd6aece47022225c5150a05a8` and
`a7efd496141b077f6a53db10dc440581ed83aaed` resolve these with lifetime-scoped
non-Send/non-Sync owner, generation checks, checked actual IOSurface geometry,
alignment, pixel coordinates, caller buffer length, and lock handling.
No archive, binary, unrelated iOS code, or user uncommitted work is included.

This candidate uses the exact hardened source pin. Publication of the
framebuffer source branch must precede remote consumer CI; a local SHA is not
a claim of hosted availability. The consumer test adaptation explicitly
labels CPU-only composed pixels with zero native identifiers and uses the
new scoped native pool. Only the extra macOS Metal/IOSurface block is host
gated; the real two-process CPU Wayland test still runs on non-macOS hosts.

Local verification at exact dependency `a7efd496141b077f6a53db10dc440581ed83aaed`:

- Default-parallel native source tests passed three consecutive runs, each
  11 macOS unit + 11 shared contract tests + 2 compile-fail ownership
  doctests, zero failures/ignored. Includes concurrent owner refusal,
  actual valid 2x2 Metal copy, short buffer, overflow/coordinates, and
  stale-generation negatives. No test-thread restriction.
- Non-macOS source compile check on installed Android target passed:
  `cargo check --offline --locked -p fb-contract -p fb-backend-macos --tests --target aarch64-linux-android`.
  This is compile-only, not actual Linux proof.
- Actual root Wawona tests, same exact dependency: all nine XKB fixture tests,
  `tests::integration::offscreen_composes_two_wayland_surfaces` and
  `tests::fs_compose::filesystem_two_processes_reach_output_contract` passed
  (11 targeted tests, zero failures/ignored). The latter bound a private
  actual Wayland socket, attached two child processes, preserved 64 bytes at
  frame 21, imported an IOSurface with generation 1 and copied 64 real GPU
  bytes at frame 25. A stale generation was rejected before handoff.
- Native product release, the entire unrelated root test suite, and hosted
  Linux/macOS CI are not asserted green.
