# Wayland protocol conformance (WLCS)

Wawona is tested against Canonical's
[Wayland Conformance Test Suite](https://github.com/canonical/wlcs) pinned by
revision and SHA-256 in the repository's toolchain manifest. The adapter drives the
production Rust compositor
through the hand-written `WWNCore*` C ABI used by the ObjC and JNI hosts. It
does not use a mock compositor or a separately implemented protocol server.

## Run locally on Linux (Cargo/xtask)

```sh
cargo xtask ci wlcs-run
```

Install the Linux build packages and validated XKB database listed in
`.github/workflows/wayland-conformance.yml`, then run `cargo xtask deps get src`
before the suite.

Results are written to `wlcs-results/`:

- `wlcs.xml`: upstream GoogleTest XML
- `wlcs.log`: complete runner output
- `summary.json`: stable, machine-readable score and per-test status
- `summary.md`: human-readable verdict and failed-test list

The default policy is deliberately strict: 100% of scored tests must pass.
Only an ordinary GoogleTest exit (0 or 1) is eligible for scoring; the four
precisely identified upstream self-test skips are never counted as passes.
A diagnostic run can use a lower threshold,
but such a run is explicitly reported as policy-relaxed:

```sh
cargo xtask ci wlcs-run --minimum-pass-rate 95 --maximum-failures 10
```

## What the integration exercises

The shared WLCS adapter:

1. creates and starts a real `WWNCore`;
2. runs its Wayland event loop on a dedicated thread;
3. gives WLCS directly registered socketpair client fds;
4. maps WLCS's client-side `wl_surface` ids back to Wawona's client-scoped
   server resources for deterministic window placement; and
5. injects synthetic pointer and touch events through the production input
   path.

It compiles against the immutable WLCS source headers and system wayland-client
pkg-config metadata. Re-declaring
the ABI locally is forbidden because that can produce an apparently runnable
adapter with an incompatible vtable.

## Viewporter pointer-size failures

If only `WpViewporterTest.when_source_but_no_destination_set_window_has_src_size`,
`WpViewporterTest.when_buffer_is_scaled_source_is_in_scaled_coordinates`, and
`WpViewporterTest.all_minus_one_source_unsets_source_rect` fail with
`Surface size too large`, inspect scene input bounds. A viewporter source crop
changes the surface's logical size, while its content rectangle also crops the
rendered buffer. Do not treat that rectangle as an xdg window-geometry crop and
expand pointer bounds back to the full buffer. For a surface with a viewport,
pointer bounds must follow the presented scene size. Setting all source fields
to -1 restores the full buffer size.

The fix belongs in the shared input path so WLCS, Linux, and Apple hosts use the
same geometry. Keep the existing expansion for xdg window geometry, which
preserves client-side shadow and resize-border input. Cover the distinction
with a local Rust regression test before pushing.

## CI policy

`Gate: Wayland conformance` runs the full battery on x86_64 and aarch64 Linux
for relevant changes, nightly from `development`, and on manual dispatch.
Reports are uploaded even when the strict verdict fails. A green job means the
full advertised WLCS profile passed; skipped tests are reported but do not
inflate the pass rate.

WLCS validates compositor-side Wayland protocol behavior. Running it on Linux
also exercises the same portable Rust core shipped on other targets, but it
does **not** prove Exact UI native AppKit/UIKit/Compose/GTK host integration, graphics-driver
conformance, or Apple/Play store compliance. Those remain separate product and
device gates.

## Unpatched upstream preview and incomplete runs

Run the independently pinned, unpatched development snapshot:

    cargo xtask ci wlcs-run --upstream-preview

It is a separate diagnostic gate, not a replacement for the stable
conformance result. Both use the same strict thresholds. If a process hangs
or crashes before producing XML, the report remains non-conformant; completed
console observations and the unfinished test are recorded separately and
never included in the official score. The runner prints at most the last
128 KiB of the raw log to hosted CI; the full raw log remains available as an
artifact.

Dec 27, 2026: stable release receipts on both architectures independently
regraded 1,221 passed, zero failed, seven skipped; four exact upstream
self-tests among the skips. [Pristine preview run](https://github.com/Wawona/Wawona/actions/runs/52216167500)
recorded 13 completed passes and 18 completed failures on each architecture
before the cursor-session-captures-pointer-image test timed out. The first
panic was an uninitialized ext_image_copy_capture_session_v1 object; later
poison panics kept the core from making progress. No preview conformance is
claimed. Clipboard, foreign toplevel and image-copy-capture behavior remain
open.

The new single-pass grader was tested with four regression tests (all passed)
and the original full stable XML/log artifacts (old and new JSON/Markdown
byte-identical for both architectures). The actual 733,810,044-byte and
749,304,627-byte preview logs both produced the same non-conformant result and
an accurate partial count (13/18/0). The console tail was 131,149 bytes
including its notice for each raw log; no official score changed.
