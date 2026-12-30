# Schema admission change (deferred, coordination required)

This branch does **not** edit `modules/schema/src/local.rs` (team lock).

## Exact change needed later

Today local module admission refuses tvOS:

```rust
// modules/schema/src/local.rs (current behavior)
// Target::Tvos => refuse / Err(...)
```

Tests under `contract/cli/tests/preflight/local.rs` assert that refusal.

To admit tvOS (and add visionOS if missing) under the **same rules as other
Apple targets** (iOS / iPadOS / macOS):

1. Allow `Target::Tvos` in the local-module match that currently errors.
2. Add `Target::Visionos` (or the repo's existing spelling) if the enum lacks
   it, mirroring iOS admission helpers.
3. Update `contract/cli/tests/preflight/local.rs` assertions from "refused" to
   the same success / feature-gate expectations used for iOS.
4. Keep Windows / watch / Exact wear rows untouched.

Coordinate with whoever owns schema/local before landing that commit. Tip and
product compositor work on this branch do not depend on schema admission for
simulator proof.
