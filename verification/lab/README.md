# Wawona orchestration lab

An agent-operable, bounded laboratory under Wawona's North Star. ALL_TARGETS is read from the canonical platforms.json, mandatory gates from north-star-policy.json, claims only from north-star-evidence.json. This lab never revises the source of truth or promotes support automatically. This draft is stacked on the North Star branch; independent product/framework work remains untouched.

## Commands (Rust, no extra runtime)

Run from Wawona repository root:

```sh
cargo run --locked --manifest-path verification/lab/Cargo.toml -- validate .
cargo run --locked --manifest-path verification/lab/Cargo.toml -- plan . src/core/compositor.rs
cargo run --locked --manifest-path verification/lab/Cargo.toml -- discover /path/to/pinned/exact
cargo run --locked --manifest-path verification/lab/Cargo.toml -- run-policy . lab-proof/policy
cargo run --locked --manifest-path verification/lab/Cargo.toml -- verify-receipt lab-proof/policy
cargo run --locked --manifest-path verification/lab/Cargo.toml -- bench-build lab-proof/build
cargo run --locked --manifest-path verification/lab/Cargo.toml -- bench-native lab-proof/native
```

The first real executable GitHub Actions matrix proves native hosted Linux/macOS/Windows identity, canonical policy admission, negative tests and two small build graph fixtures. Max 2 concurrent jobs, 3 jobs per invocation, 12-minute hard timeout, seven-day artifacts. No product or device pass from host identity. On missing toolchain or unsupported SDK, record an actual failed/blocked command and no inferred evidence. This is manually invocable and path-scoped for lab/policy edits. Public standard hosted runners only, no paid runner/VPS. A missing host profile remains a blocked or not-run gate.

Machine-readable output is the CLI API. The next xtask integration should delegate to this same Rust entry point; wwn-mcp should expose typed validate/plan/discover/verify-receipt through existing transport after review, with read-only tool definitions, canonical file paths, structured results and no arbitrary shell or workflow dispatch. No second policy or app runtime. This draft does not claim that xtask/wwn-mcp integration is already wired.

## Driver graph and coverage

registry.json is an immutable development-lane index (source commit, observed PR, actual workflow/job/manual reference, runner class, proof limitations, optional separately pinned historical receipt). The policy and profiles are authoritative. A driver reference is neither automatic dispatch nor verification. Review each lane's permissions, source commit, product pin, exact dependency closure and historical evidence before running. A current source may differ from historical proof; do not roll old evidence forward. GitHub workflows from open PRs may not be dispatchable from default branch. Reuse their pinned source/harness or execute in the same lane, then convert to reusable typed entry points with no copy/paste forks. Windows workflow's known workspace stubs cannot certify product closure. macOS native reference/manual interaction needs real execution and permissions. Web lane reuses actual bridge/Wayland guest/SHM browser harness, browser matrix across Chromium/Firefox/WebKit including desktop and touch profiles. Linux lane reuses native GTK/libadwaita and Weston virtual-display reference tests; Asteroid lane uses stock QML/Exact pairs, shape diagnostics distinct from real watch. Android/Wear lanes require real ABI packaging, device or available emulator identity, JNI/native surfaces, actual client pixels and input; build success isn't launch proof.

Planned profiles include all other OS/device categories from canonical ALL_TARGETS. External display is a capability; foldable, vehicle, XR, watch and TV constraints are actual profile axes, not universal claims. For each profile independently discover hardware/runtime/SDK, actual input modes, display/shape/insets/hinges/physical versus virtual, desktop/window model, permitted services, accessibility, CPU/GPU, lifecycle/power. Do not claim physical from VM, software rasterizer, browser emulation, SDK syntax check or screenshots. Discover Exact Contract files from actual pinned git tracked inventory, retaining every discovered demo; classify stock reference roots and record official/community source pins and licenses, genuine lab screenshots, full input/interaction results, before/after and actual product Machines/Settings/session proof separately. Discovery itself is not demo runtime proof.

Common reusable semantic checks and host-specific negative checks: protocol registry advertisement and interface versions, xdg-shell/decoration CSD/SSD, independent lifecycle/focus/close/resize, wl_shm CPU and GPU import (distinct), output/multi-display, clipboard/text/IME/activation/DnD, frame freshness/presentation timing, input, accessibility and security, permission/recovery. Same client/semantic test on all capable hosts; record OS-specific permitted alternative and evidence for unavailable capabilities. Use actual upstream client demos and two independent clients/toolkits when possible. No invented pixels, synthetic shim or self-graded screenshots. Each executed receipt must include exact product/Exact/dependency pins, actual runner/device identity and OS/SDK, command/expected/observed/exit, artifact type/hash/size, immutable run URL and distinct dimensions. Validate against canonical ledger before separate independent review. Atlas consumes reviewed canonical ledger and branch/pin freshness; an orchestration policy receipt or development-lane reference must not appear as a verified production gate. A missed/unrun gate stays visible.

## Incremental build graph (compile, link, package, prove)

Stage keys bind source/dependency closure, generated Contract/ABI/schema, actual build script rerun-if-changed and rerun-if-env-changed inputs, Cargo/Bun lock, compiler and toolchain identity, SDK and native provider identity, target triple/OS/arch, features/profile/ABI/link flags, output type and hash. Host/toolchain changes invalidate the cache. Reuse Cargo fingerprints, build dirs and native provider .rlib/static objects, not hand-rolled Rust object emulation. Cargo check is admission, not actual code generation/link. Cargo JSON compiler-artifact fresh identifies unit reuse; it does not distinguish compiler vs internal linker duration. A separate native compiler driver -c and link-driver command can be timed reliably where supported. For native C/C++/ObjC build nodes, record actual dependency closure including compiler-generated depfiles, content/command keys and SDK/library inputs, stable isolated source paths and atomic verified outputs; no stale link flags or library reuse. Separate product linking/package/sign/launch receipts. Avoid copying unchanged trees to random source paths; let stable trusted workspace leases own mutable caches.

Bun: frozen lock install, download cache only across compatible validated lock/runtime/OS keys; actual dependency graph/imports/config/generated assets/browser target define affected bundles. Don't assert zero rebuilds or reuse old output just because a timestamp matches. Verify clean/no-op/one-leaf/dependency-change/flag-change/tamper and clean reproducibility; compare same workloads and sample count, report actual output and link/package evidence. Bun fixture is not implemented here.

Build cache is mutable, disposable, scoped by trust and ABI, separate from immutable proof artifacts. Never serialize private credentials or write untrusted PR outputs into trusted cache scope. No aggressive cache upload: keep source/download cache and toolchain independently bounded, retain small receipts only, preserve independent clean CI. Reuse valid artifacts per lane; budget/retention/deferred lanes explicitly visible. No all-platform run storm from a shared edit. The planner conservatively scopes common source edits across all targets, queues only three lane references, records deferred and blocked profiles, never triggers jobs. Actual scheduling/adaptive priority policies require a later executable orchestrator, not pretended here.

Local Rust fixture uses real Cargo build of leaf/sibling/consumer, executes actual release executable after each cold/no-op/source/generated/environment/flag change and clean repeat. Native C/C++ fixture executes real -c for independent objects then separate linker driver, compares unchanged sibling hashes and causes corrupt object/executable to be invalidated. These tiny fixtures are infrastructure checks, not Wawona production benchmarks; wall-clock driver/whole-build timing is not isolated linker internals.

Official reference: [Cargo build cache](https://doc.rust-lang.org/stable/cargo/reference/build-cache.html), [Cargo build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html), [GitHub dependency cache security](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching), [Bun install](https://bun.sh/docs/cli/install), [Bun bundler](https://bun.sh/docs/bundler).

## Operational development receipt

Read-only validation of the first real product lane (Web, real Wayland client and pointer emission) is available at its registered immutable source:

```sh
cargo run --locked --manifest-path verification/lab/Cargo.toml -- verify-development . docs/evidence/lab-002/web-lane.json
# Optional: pass the exact downloaded artifact ZIP, not a rebuilt or extracted file.
cargo run --locked --manifest-path verification/lab/Cargo.toml -- verify-development . docs/evidence/lab-002/web-lane.json 17873935396 /path/to/web-wayland-real-evidence.zip
```

The command checks canonical lane/source pins, immutable workflow and successful job IDs/names recorded in the observed run, required commands, limitations, artifact IDs/sizes/SHA-256 formats, and forbids release or physical-device promotion. The optional original ZIP comparison checks raw bytes and size, with a 128 MiB bound, without extracting arbitrary files. The command does not independently download or re-run the product, nor does structure validation certify the historical observation. Reuse the existing scoped product CI and inspect actual run logs for current proof. When pins move, import a separately verified receipt rather than rolling existing proof forward.

The MSVC Rust fixture now follows upstream [Rust reproducibility test support](https://doc.rust-lang.org/nightly/nightly-rustc/src/run_make_support/parallel.rs.html) by passing /Brepro at link time and retaining the actual PE COFF header field and binary hash. The test does not normalize or overwrite output bytes. An unequal clean-repeat hash remains an explicit failed reproducibility gate even if runtime output and Cargo freshness pass.

## Frozen convergence planning

See [convergence plan](convergence.md) and machine-readable [manifest](convergence.json). `cargo run --locked --manifest-path verification/lab/Cargo.toml -- converge . [OBSERVED_HEADS_JSON]` validates the actual frozen 26-node DAG, all 18 targets, canonical provider ownership, drift and explicit Apple prerequisites. No jobs or merges. The historical registry and its existing proof bindings stay unchanged.

Native C/C++ clean-repeat hash reproducibility is required: a differing object or executable fails the lane after its receipt and bounded original before/after bytes are saved. This is a diagnostic synthetic fixture, not a product benchmark. No hash normalization is used. See [Apple simulator receipt admission](apple-receipt.md) for the separate, non-promoting evidence binding step.
