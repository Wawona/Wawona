# Schema admission change (deferred, do not land in this PR)

This branch does **not** edit Exact `modules/schema/src/local*` (team lock).
Tip Wayland present does **not** need schema admission. Exact Contract chrome
on tvOS / visionOS would.

Observed on Exact `astra/apple-004` (canonical Contract unresolved vs Ben
`4c0c672e` / Astra `astra/apple-010` `773345af`, PR #290). Re-check against
the landed base before applying.

## Exact change (when schema owners greenlight)

### 1. `modules/schema/src/local.rs` provider pick

Today local provider discovery refuses every tvOS file:

```rust
// modules/schema/src/local.rs (~line 287 on astra/apple-004)
let pick = match target {
    Target::Web => matches!(name.as_str(), "index.js" | "index.mjs" | "index.ts"),
    Target::Android => name.ends_with(".kt"),
    Target::Linux if name == "lib.rs" => true,
    Target::Linux => { /* err */ },
    Target::Windows | Target::Tvos => false,  // <-- tvOS admission block
    _ => name.ends_with(".swift"),
};
```

Minimal additive fix (keep Windows refusal):

```rust
    Target::Windows => false,
    Target::Tvos => name.ends_with(".swift"),
    // When Visionos lands in Target::ALL, same Swift pick (or Rust-painter
    // provider path once Exact UI native idiom for visionOS is decided):
    // Target::Visionos => name.ends_with(".swift"),
    _ => name.ends_with(".swift"),
```

Prefer the explicit `Target::Tvos => …` arm over dropping Tvos into `_`, so
Windows stays clearly refused and review diffs stay obvious.

### 2. `modules/schema/src/lib.rs` Target enum (visionOS only)

`astra/apple-004` has `Target::Tvos` and `is_apple` already includes it.
There is **no** `Target::Visionos` yet. If Exact Contract chrome on visionOS
needs local modules:

1. Add `Visionos` to `Target` and `Target::ALL`.
2. Extend `as_str` (`"visionos"`) and `is_apple`.
3. Wire the same provider pick as tvOS / iOS Swift (or the Rust-painter
   provider path Exact chooses for visionOS idioms).

### 3. Tests

Update `contract/cli/tests/preflight/local.rs` (and any schema unit tests under
`modules/schema/src/local/`) so tvOS (and visionOS if added) expect the same
success / feature-gate path as iOS, not empty-provider / refused. Do not touch
Windows or watch / wear rows.

### 4. Out of scope for schema commit

- Exact `host/trials/watchos/**`, `apple/src/watch_projection.rs`,
  `android/hybrid/**`, `android/tool/src/hybrid_verify.rs`
- `docs/wearos-exact3`, `docs/wearos-reference`, `host/windows/**`
- `modules/schema/src/codegen/windows.rs`
- Watch-row parts of `apps/wawona-exact3/app.contract`
- Wawona `crates/wawona-windows-host/**`, `.github/workflows/wear-*.yml`

Coordinate with schema / Exact owners before landing. Ship as its own commit
on the resolved Contract base (Ben vs Astra), not on this tip PR.
