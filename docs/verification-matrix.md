# Verification matrix

Decision recorded 2026-10-06. Updated 2026-10-07 for shipped Verification
report gates, severity policy, and agent navigation.

A passing tool is evidence for a **named function** under **named assumptions**.
It is not a claim that Wawona, Relay, Weston, Niri, Smithay, SwiftUI, ART, the
NDK, or a flake product attr is proved.

Host verifiers never link into an App Store, TestFlight, or Play binary.

Canonical status lives here. Skills and rules point at this file.

## Why this exists (fragility and optimization)

Verification is how Wawona keeps a large multi-language tree from rotting into
untyped shortcuts:

| Pressure | What the gates force |
|---|---|
| Duplicate policy (SSH host, rect clamp, keycode OK) | One Rust (or cproof) owner. Swift/Kotlin stay frozen differentials. |
| "Optimize" by deleting bounds checks | Kani / Verus / CBMC / cproof helpers reject the shortcut. |
| JNI / SHM pointer math | `wawona_shm_rect_in_pool` and `wawona_copy_capped` before use. |
| Racey counters / presenter | Loom, CDSChecker, TSan on the named sites. |
| Silent CI skip | Missing pinned tool is a finding. Unpinned research provers warn. |
| Flake eval rot | Parse every `.nix`. Format-check `flake.nix`. Metadata must load. |

**Code optimization** means keep hot paths, but move proof-facing logic into
small pure helpers (`src/core/invariants.rs`, `src/platform/cproof/`). Do not
inline a second copy in Swift, Kotlin, or a "faster" C fork. Fuzz and Kani
point at the same helpers product code calls.

**Reduce fragility** means fail closed on the production-critical surface
(formal Rust, clamp fuzz, SSH vector, Gradle tests, nix parse) and record
honest warnings for tools that are not yet pinned on Ubuntu 24.04 GHA.

## How to navigate (agents and humans)

```text
1. Read this file (status + severity).
2. Skill: wawona-formal-verification (how to run / what not to claim).
3. Rule: wawona-mission-critical-assurance (tiers + AI parity).
4. Change code in the helper the gate already names.
5. Local: bash scripts/verify-<surface>.sh verification-out/<surface>.ndjson
6. CI: workflow Verification (verify-all.yml), check name "Verification report".
7. Failures: one NDJSON row per finding (tool, file, line, rule, failure, fix).
```

| You are changing… | Open first | Local script |
|---|---|---|
| Relay VM / MMU / virtio | `Relay/verification/PROOF_OBLIGATIONS.md` | `Relay/scripts/verify-formal.sh` |
| Clamp / sanitize / generation counter | `src/core/invariants.rs` | `cargo xtask prove formal` |
| Wayland protocol erroneous checks | `src/core/wayland/protocol_proofs.rs` | `cargo xtask prove protocol-proofs` (via `cargo xtask prove formal`) |
| Owned C helpers / JNI bounds | `src/platform/cproof/wawona_cproof.h` | `cargo xtask prove c` |
| SSH host string policy | `src/domain/validation.rs` + `verification/ssh_host_vector.tsv` | `cargo xtask prove swift` / `cargo xtask prove kotlin` |
| Android MachineInputSanitizer | Kotlin + `verification/kotlin/SanitizeHarness.java` | `cargo xtask prove kotlin` |
| Flake / `.nix` parse | `flake.nix` | `cargo xtask prove nix` |
| Org small Rust flake | `rust-repo-floor.yml` | cargo clippy/deny/test |
| Org small Nix flake | `nix-repo-floor.yml` | parse + floor |

Operator ruleset (needs wrapped `gh` via pass; unset a stale `GH_TOKEN`):

```bash
# cargo xtask secrets ruleset Wawona/Wawona
```

OrganizationAdmin may bypass so the workflow that produces the check can land.
Do not leave enforcement disabled after bootstrap.

## Severity policy (2026-10-07)

| Class | Severity | Job exits non-zero? |
|---|---|---|
| Pinned tools that must run (Kani, Verus, Miri, cargo-fuzz ASan, SSH vector, Gradle test/detekt/lint, nix parse, flake metadata, cproof ASan/CBMC/tidy) | `error` | Yes |
| Unpinned research installs (Rudra, MIRAI, Prusti, Creusot, Flux, Aeneas, Haybale) | `warning` | No (until a pinned GHA path exists) |
| Not on Ubuntu 24.04 apt (Frama-C, KLEE, CPA) | `warning` | No |
| CDSChecker missing until a pinned GHA install | `warning` | No |
| SpotBugs on AGP 9 (BaseExtension removed) | `warning` | No |
| JBMC / JPF missing on runner | `warning` | No |
`cargo xtask report summarize` fails only on `severity: error`.
Silent skip of a **pinned** tool is still forbidden.

## Running today (wired)

### Relay (`formal-verification.yml`)

- Kani 0.68.0 on `relay-vm`.
- Verus `0.2026.09.27.3cf1832` on `verification/verus/relay_vm_invariants.rs`.
- Miri nightly `2026-09-29`.
- cargo-fuzz 0.13.2: `page_translate` and `vsock_packets`, 60s, prefer ASan.
- Clippy correctness/suspicious, cargo-deny, locked tests, ARM64 corpus.
- proptest on `ram_span_ok`.
- Loom lifecycle in `verification/loom-lifecycle` (`RUSTFLAGS=--cfg loom`).
- Heavy research prover installs: warn until pinned.

### Wawona (`verify-all.yml`, workflow name Verification)

Push and PR on `development` / `master`. Final job name **Verification report**
(required ruleset check).

| Script | Surface |
|---|---|
| `cargo xtask prove formal` | clippy, deny, proptest, Kani, Miri, Loom, Verus (rect + sanitize), protocol proofs |
| `cargo xtask prove heavy` | cargo-fuzz ASan 60s (helpers-check); research installs warn |
| `cargo xtask prove c` | cproof ASan/UBSan, clang-tidy (cert/bugprone on cproof TU), scan-build, CBMC, Valgrind, MSan, CDSChecker harness when installed, TSan; Frama-C/KLEE/CPA/CDSChecker warn if missing |
| `cargo xtask prove swift` | SSH vector (Swift Testing), strict concurrency, ASan/UBSan/TSan |
| `cargo xtask prove kotlin` | Kotest, detekt, lint; SpotBugs/JBMC/JPF warn if unwired/missing |
| `cargo xtask prove nix` | parse all `.nix`, flake metadata; no Nix formatter floor (alejandra/nixfmt forbidden); `nix flake check` stays in Gate: packages |
| `cargo xtask verify no-nix-store` | product surfaces must not embed `/nix/store` paths |
| `cargo xtask verify no-nix-shell-entry` | `scripts/` and `fastlane/` must not require `nix develop` / `nix build` as entry |
| `cargo xtask prove bend` | Bend 2.0.40 on `verification/bend` (`bend PROOF.bend` and `--verdict`). Session, nav, keyboard eligibility, clamp axis, SSH port, and protocol predicates. Error if a `.c`/`.h`/`.js` output sits in that directory. Error if `LAWS.bend` disagrees with `laws.lock`, or accepted laws/target memberships are lost relative to the immutable PR base. Required North Star child job of Verification report |

Helpers: `src/core/invariants.rs`, `src/core/generation_counter.rs`,
`src/core/wayland/protocol_proofs.rs`, `src/platform/cproof/wawona_cproof.h`,
`verification/ssh_host_vector.tsv`, `fuzz/` → `verification/helpers-check`
(not the full compositor crate). Functional catalog rows must match
`PROTOCOL_PROOF_OBLIGATIONS` or **compile fails** (`build.rs`).

Reusable floors (other flakes call these; job names are **not**
"Verification report"):

- `.github/workflows/nix-repo-floor.yml` (job Nix floor)
- `.github/workflows/rust-repo-floor.yml` (job Rust floor)
- Wawona path-filtered `nix-floor.yml` wraps the nix reusable workflow

### Org floors

- Per-repo `rust-floor.yml` / `nix-floor.yml` where wired.
- Org-quality OSV: no `continue-on-error`.
- Terminal and ToolbarKeys have `org-quality.yml`.
- agent-device has a Swift sanitize job.

## Branch ruleset

`development` requires the check named **Verification report**.
Promote only with Gate: packages, Verification report, and Gate: products green.

Auth: use the pass-wrapped `gh` from nix-darwin (unset a bad agent `GH_TOKEN`).
See `cargo xtask secrets ruleset` (OrganizationAdmin bypass allowed).

## Miri callers

Miri is requested for: `wwn-phoon-rs`, `ToolbarKeys`, `Terminal`.

| Repo | Status |
|---|---|
| `wwn-phoon-rs` | Miri on via `rust-floor.yml`. First CI red names the blocker here. |
| `ToolbarKeys` | Same. |
| `Terminal` | Same. |

A silent skip is forbidden. If Miri cannot load a crate, add the exact error
string to this table and keep the job red until fixed or the row is written.

## What a green job is

A green **Verification report** means every child job succeeded and the
aggregator saw no `severity: error` rows. Warnings may still appear in the
markdown summary. A green row is not a whole-product proof.

Creusot, Prusti, and Flux see safe Rust only. A green Creusot run does not
extend `Relay/verification/PROOF_OBLIGATIONS.md`.

## One implementation

`sanitize_ssh_host` in `src/domain/validation.rs` owns SSH host rules.
Swift and Kotlin copies stay frozen. Differential tests only.

No Dafny, F*, KeY, JML, or Lean product code. No CompCert. No seL4 rewrite.
Bend 2 laws live in `verification/bend/`. The checker and `--verdict` are the
gate. Bend's C backend is not linked into the compositor, Exact, or a store
binary.
No Astrée, Polyspace, Coverity, SonarQube, Helix QAC, VCC.

## Nix

On **Wawona** (`cargo xtask prove nix`):

- `nix-instantiate --parse` on every `*.nix` (error if broken)
- `nix flake metadata` (error)
- No alejandra, nixfmt, statix, or deadnix in prove/Verification floors (product builds use `cargo xtask`)
- Full `nix flake check` remains Gate: packages work

Verification also runs `cargo xtask verify no-nix-store` and `no-nix-shell-entry` on Ubuntu (no Nix install required).

On **other org flakes** (`nix-repo-floor.yml`): parse + flake metadata when `flake.nix` exists; no formatter floor.

Vendored third-party trees need an explicit path allowlist row here. Silent
skip is a red report entry.

## Failure report

Aggregator: `cargo xtask report`. NDJSON fields:
`tool`, `file`, `line`, `rule`, `failure`, `fix`, `severity`.

## Hard rejects

- Whole-product proof claims
- Soft-skip of a **pinned** required tool
- Mode B / JIT / private API in store IPA
- ACSL that certifies a stub as the compositor
- Growing `input_android.c` into a keymap product
- `continue-on-error` on OSV
- Second copy of clamp / sanitize / keycode policy outside the named helper
- Bend-generated C, JS, or a native binary linked as compositor or Exact logic
- Claiming research provers (Rudra, MIRAI, …) are green gates while they only warn


### Local macOS dependency migration observations

The inventory and migration graph are generated host diagnostics rather than
portable source. New observations belong under the already-ignored
`target/deps-migration/macosx/` directory; the producer and graph reader share
that location and retain the original install and load names for diagnosis.
The historical 202-artifact inventory is preserved verbatim in Git at
[353ce5a0c8cf7f1fe40bcca2b94479058efd78d1](https://github.com/Wawona/Wawona/blob/353ce5a0c8cf7f1fe40bcca2b94479058efd78d1/.agent-device/deps-migration-inventory-macosx.json)
(Git blob `f617fd99b9d1909aa92d57dac564ef39e9336a58`, SHA-256
`3f6e0411c383772078822210aa038682a49cb08b8a92d6aac493241f9323ec73`).
It is not evidence of a currently provisioned or verified dependency slice.
The source-tree verification rules remain unchanged.
