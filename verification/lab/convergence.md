# Frozen integration plan: 18 targets, one product

This planning-only snapshot complements the historical lane registry. It does not move any branch, run product jobs, merge, update the compatibility ledger, or certify production support. Freeze at 2026-12-26 20:29 UTC. Current owner bases: Exact #2 `26bc873f4128e42d4b4ea964e809fdea25fac940`; Wawona #257 `323e19d1ba4ff41b5faf3241a78ca85f199f0e7d`. Wawona's declared framework pin `bcbc6b83ea8efe70fb3832fdf91ab2253826474b` differs from the 037 reported Exact build. Do not paper over this by assigning new SHA to historical evidence.

Run from Wawona root:

```sh
cargo run --locked --manifest-path verification/lab/Cargo.toml -- converge .
cargo run --locked --manifest-path verification/lab/Cargo.toml -- converge . docs/evidence/lab-005/observed-heads.json
cargo test --locked --manifest-path verification/lab/Cargo.toml
```

The optional heads input is a **previously observed** complete public branch-head snapshot, not a live network check. Refresh explicitly with `git ls-remote https://github.com/Wawona/Wawona.git refs/heads/<branch>` (and the Exact repo), capture the `{"schema":1,"heads":[{"id":"...","head":"<40 hex>"}]}` format for all 26 tracked nodes. The CLI refuses missing, duplicate, unknown or mutable pins. It detects actual branch drift, separates historical immutable proof from observed source, outputs a topological dependency graph and exact source path overlap, validates ALL_TARGETS and one canonical owner per boundary, and **dispatches zero jobs**. It neither resolves Git conflicts nor assigns proof status to a product.

## Convergence order and actual conflicts

1. Freeze policy #259 and shared Exact #2, independently replay Exact #3 Linux, #4 AsteroidOS, #5 Wear OS and #7 browser accent against Exact #2; inspect semantic roles, Android provider closure, native host layouts and regenerate/check one lock. Individual dry-runs against frozen #2 were clean. Exact #3/#4/#5 pairwise dry-runs were also clean; this is not a cumulative all-host build or functional proof. No unrelated Exact 2 history.
2. One Wawona Contract and app domain: freeze #257, resolve #269 durable transaction interface before landing product branches' UI mutations. Native revisioned storage and IndexedDB actual tests passed separately, but product registers neither an end-to-end unified durable provider nor migration. Shared Contract is not an OS fork. #269 text dry-run clean despite overlapping Contract; resolve semantic save/rollback/tag/pin state deliberately.
3. One native Rust Wayland core and authenticated frame/seat transport: preserve native non-Unix portable I/O, common stock Smithay #277 and ordered Windows-only #282 profile (via #280). Actual #256/#257 three-way conflict at `crates/wawona-bridge/src/bin/wawona-bridge-host.rs`; reconcile authenticated protocol from #260 with native Windows guard/IO, not a replacement. Branch-level #258/#260 conflict exactly `apps/wawona-exact3/app.contract` and `exact3-integration.toml`; #258 also shares app.json but that file auto-merged. Android #274 conflicts app.contract. #261 and #277 GitHub reports nonmergeable although frozen local explicit-base dry-runs were clean; #272 similarly. Treat this discrepancy and drift as a reason to recheck, never to bypass.
4. Linux #258 consumes shared bridge and native GTK host #3, preserve actual active pointer run. Android #261/#274 unify one package path, then #276 private XKB/startup, #279 local SHM, #281 causal native touch. Wear #265 is proof-only, **not** a competing product provider. Asteroid #272→#273→#275 shared portable icon/hit-target/scroll changes, then #278 native frame provider; 050 fixed route header action has zero rect, so solve shared route/layout in Exact rather than hide it or keep tuning watch sizing. #262 is reference workflow only. Latest 047 frame/pointer/touch/cancel proof remains independent.
5. Recheck all 18 canonical target profiles with shared semantic vectors, actual native UI conventions, stock reference comparison and real client evidence. Physical versus emulator, GPU/CPU, local versus remote, gesture/multi-contact/IME and platform permissions remain separate. No generic web UI on native hosts. Apple simulator/physical gates, vehicle safety/template and spatial constraints are explicit.
6. Keep source-only proof #277/#280/#282 and lab #270 separate from product/physical acceptance. Cache reuse requires exact content and ABI key + linked output hashes; compatible-prefix fallback must clean local outputs. Existing 3-host fixtures reproduced same-mtime stale reuse, not a product speed claim.

## Current work preservation

- Linux #258 run 52003735387 observed in progress; no duplicate product dispatch. Existing GTK/core proof is not actual native pointer proof until terminal and independently archived.
- Wear #265 run 52000426908 actual four KVM emulator shapes; archive advanced from frozen `0b651f01` to `76c1c61c` after freeze. Source evidence remains bound to the frozen runtime test, not an arbitrary refreshed head. No product Watch support. Two stock lower icon buttons absent, scroll extent differs.
- Asteroid #278 run 52000392186 failed Settings destination 0/15, all 15 native actions applied; owner stopped further runs. Native 047 frames and input evidence retained, no invented header geometry.
- Web #260 complete scoped motion/cancel and actual six profiles, previous pointer/scroll/keyboard independently verified. Frozen branch has current #257 conflicts. Product changes paused until convergence; WPE mouse release passed expanded gesture sequence, prior cancel-only click suppression remains a documented engine-specific limitation.

## Apple local readiness

Historical 037 receipt reports actual iPhone/iPad simulator pixel handshake, native touch, rotation and stop/restart, but its source pin does not currently match declared product pin. Actual tracked runner hardcodes app path, temporary generated project/client path, shared sync and masks client and xcodebuild exit via `|| true`. The committed `Tests/ios-xcuitest` sources exist; the required Xcode project, raw xcresult and claimed SHA256SUMS were not present in the frozen evidence tree. A local build-for-testing is **not** simulator runtime. Until harness parameterizes pinned app and committed test client, simulator discovery, unique per-profile directories, exit propagation and bounded cleanup, this lane is blocked. The typed plan lists required receipt fields and command shapes. A future owner/local Apple test must bind actual framework/product/SDK and artifact hashes, real simulator identity, exact test/tool exits and client cleanup; physical device proof separate.

## Read-only audit reproduction

Use immutable Git commits and explicit known merge bases. Example, from a disposable bare metadata clone; no working tree or branch updates:

```sh
git init --bare /tmp/wawona-audit.git
git -C /tmp/wawona-audit.git remote add origin https://github.com/Wawona/Wawona.git
git -C /tmp/wawona-audit.git fetch --no-tags --depth=1 --filter=blob:none origin <frozen-base> <frozen-head> <merge-base>
git -C /tmp/wawona-audit.git diff --name-only --no-renames -z <merge-base> <frozen-head>
git -C /tmp/wawona-audit.git merge-tree --write-tree --name-only --merge-base=<merge-base> <frozen-base> <frozen-head>
```

The audit uses full Git tree deltas (including >300-path PRs), with exact total counts and base-overlap paths. Runtime-overlap index excludes docs/evidence/workflow, captures, logs and vendored third_party to highlight shared code; source profile conflicts and full tree counts remain separate. `merge-tree` materializes local synthetic tree objects, never a merge commit, and exit 1 records actual content conflicts. A clean dry-run is only text mergeability at frozen pins, not semantic correctness. A change of observed head requires refresh/review, and a clean merge must still run actual semantic/regression gates.

## Candidate drift and observed extensions

An optional observation file may now supply `candidate_extensions` with distinct repo/PR/branch/full-head/full-base and explicit `requires`. Extensions remain unreviewed and dispatch nothing; a reviewed graph refresh must recompute real diffs and ordering. The existing frozen graph and proof pins remain unchanged.

See [Apple simulator receipt admission](apple-receipt.md) for source/artifact binding before any runtime claim.
