# Native product Wayland proof

Run only on an authorized Mac with a booted, otherwise unused simulator, the
canonical pinned `Wawona.app`, and the XCTest project which contains these
checked-in `WawonaProductUITests.swift` and `HostApp.swift` sources:

```sh
mkdir -p /path/to/proof-output
./scripts/run_ios_xcuitest.sh SIMULATOR-UDID iphone \
  /path/to/Wawona.app /path/to/WawonaXCUITest.xcodeproj /path/to/proof-output
```

The project and application are explicit inputs; the runner compiles its Rust
handshake client from the committed xtask lockfile and caches it in the xtask
target directory (or explicit `CARGO_TARGET_DIR`). It does not build or
resolve an arbitrary framework revision. Qualify their source pin and artifact
receipt separately. The script creates a private, unique run directory with
unfiltered `xcodebuild.log`, `client-build.log`, `client.log`, screenshot PNGs, two new JSON
receipts and `.xcresult`. Preserve those even after a failed run. A pre-existing
app socket marker fails closed; the runner does not delete or take over an
existing session. Prepare a clean simulator using normal developer tooling.

No stage can advance because of a client timeout or fallback resize. The
client must observe required registry globals, initial XDG configure,
matching touch down/motion/up after a red capture acknowledgement, distinct
nonzero XDG configure acknowledged by the XDG surface after an explicit
rotation request/baseline handshake, and releases of every sent
buffer. XCTest must validate exact RGB and explicitly pass. Stop must unlink
the first socket; restart must create a different live socket. Both subprocesses
must exit successfully. The historical `docs/evidence/exact3-037` receipts are
retained byte-for-byte; they predate this stricter gate and are not evidence
of a replay under it.

## Runner regression fixture

```sh
./Tests/ios-xcuitest/test_runner_fail_closed.sh
# Native wire framing and real SCM_RIGHTS tests (no compositor or simulator):
cargo test --locked --manifest-path xtask/Cargo.toml --bin wwn-shm-handshake
```

This executable fixture compiles a tiny synthetic Rust Unix socket listener
and substitutes mock Cargo/Xcode/client executables on its own PATH. It checks stale
markers, client compilation/process failures, missing test execution/summary, reused socket and
successful orchestration without running Xcode, touching a simulator, or
claiming any real product pixels. It is intentionally not a product acceptance
predicate. The actual protocol client now runs as the Rust `wwn-shm-handshake`
xtask binary; historical Python proof evidence stays in Git history.
Actual Apple replay, project build, and full pinned contract
verification are still required.
