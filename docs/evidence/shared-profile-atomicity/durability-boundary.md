# Exact 3 profile catalog durability boundary

This is a separate shared product draft, not a change to user-owned PR #257.
The prior acknowledgment patch prevents the ten persisted override arrays
from moving before the pure app.ts profile operation accepts. An accepted
in-memory operation is not durable storage acknowledgment.

## Candidate storage protocol

The Exact 3 catalog and all ten override arrays travel in one versioned
snapshot. The store, not the UI, assigns the next revision. Save and delete
must supply the expected stored revision; a concurrent stale edit is a
conflict, not a last-writer-wins overwrite. The shared app.ts remains
responsible for domain calculations and validation. The transport envelope
does not replace the original native v1 machine profile schema.

- Unix native candidate: actual app-private directory, lock, bounded JSON
  document, temporary file sync, atomic replacement and directory sync.
  Before-install failures preserve the old snapshot. Following a visible
  replacement, a failed directory sync is **indeterminate** and must be
  reconciled by loading the durable revision; it is never called rollback.
- Browser candidate: native IndexedDB readwrite transaction with revision
  check and whole-document replacement. Resolve success only on transaction
  completion, not a successful put request. Report actual strict or browser
  default durability mode. Tests abort a real transaction after put.
- Missing storage, corrupt storage, invalid complete payload, and stale
  revision are distinct. Never seed over corrupt data.
- The candidate module exposes only typed asynchronous load/commit operations.
  There is no webview, UI JavaScript bridge, or simulated native persistence.

The production manifest does not yet register this new module. Existing
Contract actions and the earlier acknowledgment patch remain unchanged.
Native host wrappers and actual generated provider admission, platform
private path selection, and end-to-end application mutation are still open.
Windows needs a native file-store adapter; Apple and Android need the common
Rust durable store linked through their platform module ABI. The Web module
still requires actual Exact package admission after all target providers exist.

## Migration and acceptance

Follow [Exact's migration guide](https://exact.expo.dev/docs/migrate):
root `persist` values are small settings, not a durable multi-record commit.
The current legacy catalog and override values remain untouched until an
explicit read, conversion, durable commit, and verified readback. The user
must not lose data on upgrade. Keep the current pure app.ts calculations and
one Contract; eventually every profile mutation, including tag and pin
updates, uses the same transaction protocol.

A committed receipt may advance the shared catalog and all overrides.
A refused receipt retains the original state and editor; a conflict
requires an explicit reload/retry; an indeterminate result requires a
readback before reporting success. No host can claim a completed save
simply because the engine accepted a turn.

The isolated proof Cargo package compiles the actual product Rust source,
not a copy, with the exact same root-lock crate identities. The browser
test uses real Chromium, Gecko and WebKit persistent user-data directories,
actual transaction abort, concurrent tabs, reload, browser reopen, and
corruption refusal. These are storage-layer tests, not a product UI,
physical-device or complete platform proof.

## Actual native witness

Rust 1.100.1, Linux x86_64, real local filesystem.

`cargo test --locked --offline --manifest-path verification/profile-catalog-transaction/Cargo.toml -- --nocapture`: exit 0, 5 passed, 0 failed.

Source SHA-256: `5e01bed09fd28da52ad6d99fd04fd9107910d0e3ef578f4ae28d7669a0fb1560`

Proof lock SHA-256: `9b37be7e705f000576b447152ca20d79dea4f3d5b3126e0f4f4c5e35a0731276`

All 24 external proof lock package identities/checksums match the product lock. Browser hosted execution is pending at this checkpoint.
