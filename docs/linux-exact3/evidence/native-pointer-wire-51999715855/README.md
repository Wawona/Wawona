# Hosted Linux native v2 checkpoint: wire fixture refusal

Run: https://github.com/Wawona/Wawona/actions/runs/51999715855 ; job 160776828769, candidate 31e6d55ad4114deb158e031c3a5f76377f50114f, Exact e7abe9d7a231bafac10007bb972b05275a495d9a.

Observed job steps:
- pinned native SDK provisioning: success
- native toolbar admission/worker: success
- native semantic foreground: success
- canonical linked Rust compositor, five new native pointer ABI exports, native dependency resolution, no-op same bytes: success
- shared native viewer library: 29/29 passed, native bridge host: 11/11 passed
- actual host wire integration: refused fixture prior to handshake, exit 101. No actual product package, launch, native pointer or pixels from this run; they were skipped.

Actual linked core compile/link: 219944 ms, 228 rebuilt; next unchanged build 153 ms, 228 fresh, zero rebuilt, zero staged files copied; SHA256 check passed. Previous independent real Linux product read-only proof remains unchanged.

Raw failure:
```
thread 'actual_host_authentication_and_shared_pool_frame' (24163) panicked at crates/wawona-bridge/tests/read_only_viewer_host.rs:65:9:
bridge host exited: wawona-bridge-host: Web bridge control and pool require private (0700) parent directories
test actual_host_authentication_and_shared_pool_frame ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
error: test failed, to rerun pass `-p wawona-bridge --test read_only_viewer_host`
```

Original hosted artifact 17933167238 (59273 bytes; GitHub-reported ZIP SHA256 555fa7bca1ba6a434744d393a6e333beb575a27d5be3d7d68820a6d90597b2ac), available from the run above; artifact export has not been independently downloaded/hashed here. Core reuse artifact was skipped by original workflow ordering. This retry must rebuild the linked core from unchanged sources since no binary artifact exists to reuse; future successful native link is archived before downstream wire tests.

Correction: atomically create a child directory with Unix mode 0700 and assert mode, then use it only for test pool/socket. Both stock GTK producer and real pointer guest workflow already create private paths via `mkdir -m 700`; unchanged. Production private directory enforcement and wire behavior are unchanged. No support promotion.
