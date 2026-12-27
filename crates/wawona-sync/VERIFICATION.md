# Standalone sync core verification

Source recovered byte-for-byte from the tested Linux source archive
(SHA-256 eaf121a836b350a8b1af564b11fabfd53d361d77599f0daca8007075aaf50849).
Linux x86-64 Rust 1.100.1 original six tests passed; exact lockfile retained.
The nested workspace marker isolates this proof from Wawona's root workspace.
Rustfmt was applied and the formatted candidate was independently rerun on
arm64 macOS with Rust 1.100.1 (20ddd0171 2026-11-25).

Commands (from this directory):
```sh
cargo +1.100.1 fmt --check
cargo +1.100.1 test --locked --jobs 2
```

Both exited 0. Clean dependency build succeeded in 46.43 s; after formatting,
incremental compilation finished in 1.60 s and 6 tests passed in 0.15 s.
These are local observations, not a product performance benchmark.

- strict_allowlist_refuses_secret_and_device_fields
- authenticated_envelope_roundtrip_and_negative_cases
- tombstone_wins_against_concurrent_edits_and_replay
- concurrent_conflict_must_be_resolved_explicitly
- three_devices_offline_and_idempotent
- no_cross_field_parents_or_cycles_or_duplicate_ids

No compiler warnings. No product build, transport, key enrollment, native UI,
paired watch, or physical device was exercised by these tests.
