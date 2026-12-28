# Bend 2 laws (specification only)

Bend 2.0.40 checks these files. The compositor does not compile them.

| File | Role |
|---|---|
| `job.bend` | Models of the Rust helpers below |
| `LAWS.bend` | Requirements. Review edits here on their own |
| `laws.lock` | Accepted law body hashes. A PR must retain every entry from its trusted base; new laws may be added |
| `PROOF.bend` | Proofs that those requirements hold for the models |

| Law group | Rust helper |
|---|---|
| Start and Stop | `crates/wawona-laws` `machine_phase` |
| Keyboard eligibility (close removes the id, select refuses a missing id, close clears that focus) | `crates/wawona-laws` `focus` |
| Machines / Settings back, open, select | `crates/wawona-laws` `nav_place` |
| Damage rect stays inside its limit | `src/core/invariants.rs` `clamp_rect` (non-negative axis) |
| SSH port 1..=65535 or fallback | `src/domain/sanitize_ssh_host.rs` `normalize_ssh_port` |
| Generation step, gamma length, fractional scale floor, idle remove, commit hold, duplicate reject, oneshot, fifo, power/tearing bit, alpha mode, content hint, cursor, single pixel, viewport size | `src/core/generation_counter.rs`, `src/core/wayland/protocol_proofs.rs` |
| Exact writes, pin/sort/tag flip, waypipe remote, blank save, hidden section | `crates/wawona-laws` `ui` |
| One native sidebar (Library and painted columns promote to the catalog) | `job.bend` `sole_sidebar`; Contract action `showMachinesLibrary` in `crates/wawona-laws` `coverage` |
| Alpha factor, empty DRM lease, export/shortcut absent, fractional source without dest | `job.bend` `factor_ok`, `lease_empty`, `absent`, `frac_reject` |

`crates/wawona-laws` `coverage` fails if an `app.contract` action, a `PROTOCOL_CATALOG` interface, or an erroneous-check helper has no row. Interfaces with `ErroneousChecks::None` are no-client-error. Viewport out-of-buffer and xdg anchor negatives are `kani` (Bend `Nat` has no negative). The same laws cover every `ALL_TARGETS` host. visionOS, tvOS, and watchOS `exact_ui` stay `planned`.

```bash
export PATH="$HOME/.bend/bin:$HOME/.elan/bin:$PATH"
export BEND_NO_TELEMETRY=1
cargo xtask prove bend
```

`cargo xtask prove bend` runs `bend PROOF.bend` and `bend PROOF.bend --verdict`.
`--verdict` needs Lean v4.34.0 (`leanprover/lean4:v4.34.0` via elan). The
checker alone is not the kernel verdict.
It refuses a `.c` file in this directory. Bend's C, JS, and native backends
are not product targets.

`nav_place` follows the one-level nesting in `exact/apps/wawona/app.contract`.
Settings is a cover over the Machines catalog. Back from Settings returns to
Machines.
Exact calls these Rust functions later through the data seam.

The clamp laws are the non-negative axis (`x`, span, and limit are `Nat`).
Negative inputs stay on the Kani harness in `clamp_rect`. String cleanup for
SSH hosts stays on `verification/ssh_host_vector.tsv`. Concurrent bumps stay
on the Loom counter. Fractional scale's law is the floor of 120. A concrete
`100 * 120 / 100` reduction runs the Bend kernel out of fuel, so that numeral
is not a separate law.

Rust tests for these helpers: `cargo test --manifest-path verification/helpers-check/Cargo.toml`.

## North Star gate

The Rust `xtask` tooling enforces the accepted requirements in addition to the
Bend model. On an ordinary pull request:

```sh
cargo xtask prove bend --trusted-base "$BASE_SHA" --out verification-out/bend.ndjson
cargo test --locked --manifest-path xtask/Cargo.toml --test north_star
```

The trusted base is the immutable GitHub PR base commit (not a candidate-chosen
file). The gate checks the current law lock against the law bodies, retains
all accepted law names and hashes, retains all platform identities and alias
memberships from `platforms.json`, and requires both the Bend checker and
Lean kernel verdict. The protected Verification report includes this lane.
A missing executable, empty/ambiguous lock, absent verdict, or a deleted
platform or law fails. Both proof tools are pinned and their release archive
hashes are verified on CI; neither is linked into Wawona.

The retention predicate has three Bend laws and an exhaustive Rust truth
table. Rust's inventory parser and map comparison have additional negative
tests. This establishes retention of the named obligations, not correctness
of every Rust function or native UI. Bind future model laws to actual
production Rust transitions with exhaustive/differential or Kani/Verus
checks; preserve native visual, protocol, security, packaging and physical
device evidence as separate gates.

An ordinary agent may add a law with a proof and production trace, but must
not weaken an accepted law, remove a platform, or modify the checker to
authorize itself. Intent changes require separate owner review of the
existing obligation, replacement, impact and mutation test. The base
comparison is not a security boundary against someone with permission to
rewrite protected CI itself; keep the policy and gate under separately
controlled review/rulesets. Do not use a candidate-defined "approved" flag to
override the gate.

### Next North Star obligations (not yet proven)

| Obligation | Verification owner |
|---|---|
| Mode A cannot carry Mode B-only capabilities; Mode B targets iOS/iPadOS 13 through latest | Rust artifact policy and actual Mach-O / entitlement / install receipts, with explicit blocked versions |
| Wayland only advertises negotiated host capabilities | Production Rust protocol helpers, model laws and real client registry/readback tests |
| Expanded layouts always have a valid selection or intentional empty state; session lifecycle and window policy remain consistent | Shared Contract and Rust transitions, Bend laws, real native interaction tests |
| Native UI quality and density do not regress across supported OS versions and watch shapes | Measured stock comparison, actual layout and interaction receipts. A theorem cannot grade taste |
| Every published support claim is qualified by matching commit, build, device, interaction, protocol and channel receipts | Rust release admission and independently verifiable artifacts |
| Clean, slim, fast build and runtime budgets | Measured compiler and runtime benchmarks, no new product proof-tool dependencies |

Do not claim one model covers the entire application. A new requirement must
name its production binding, positive/negative checks and unproved states.
