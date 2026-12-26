# Shared Smithay source convergence candidate

Scope: independent, source-only bootstrap for the proven Web native touch cancellation patch. This draft stacks on Web #260 and leaves the canonical root Cargo.toml and Cargo.lock unchanged. It does not admit any other target, change a user-owned branch, or require existing lanes to rebase.

## Why

Stock Smithay 0.7.0 drops cancellation after a touch was framed. Actual Web proof in exact3-web-023 demonstrated 0/2 original public TouchHandle regressions, 2/2 patched, all 30 actual browser profiles, with Chromium native cancellation callbacks. The scoped Web overlay prepared and restored a lock only in its disposable CI checkout. We need a single portable source bootstrap before propagating the corrected dependency.

## Candidate

Use the existing independent Rust xtask, no added Cargo dependencies:

`cargo xtask source-patch smithay --archive /path/to/smithay-0.7.0.crate`

The default destination is .deps/src/smithay-0.7.0. Existing output is verified against all source bytes, not replaced. `--check` verifies without writes; explicit `--fetch` can acquire a missing archive at its exact content-addressed cache path, and default operation is offline. It refuses a bad root lock, archive, patch, wrong or incomplete tree, same-mtime tampering, symlink/special paths, path traversal, duplicate/case collision, and unrecognized platform patch stack. It applies the one exact hunk with Rust string matching and hash checks, not an external patch binary. Output is staged and renamed only after the full bytes pass. Receipts pin archive, patch, original/patched touch file, bootstrap source, root lock, every actual file and deterministic full-tree SHA. Source-only proof is not compositor ABI or runtime proof.

A local earlier prototype of the Rust module compiled against the current xtask direct dependency versions; subsequent root-lock and bootstrap-source identity checks are included in this candidate and must be compiled by CI. Local registry archive retry was blocked by network and cloud executor disconnect; do not claim materialization passed for this new Rust implementation yet. Existing Python overlay and actual 30-profile Web proof remain valid.

## Canonical adoption, after this source gate

1. Confirm all independent Linux/Android/macOS/iOS/Wear/Asteroid/Web source roots and active patch profiles. The common upstream anchor is Smithay 0.7.0 registry SHA 740cea6927892bc182d5bf70c8f79806c8bc9f68f2fb96e55a30be171b63af98. Never silently overwrite a path-patched target.
2. Windows #256 at 7bdc3b9dd614 already uses third_party/smithay and a source-less root lock with extra wawona-portable-io. Its vendored touch module blob 723148b225d721980fbba12d2b1b77f06ab41d00 is byte-identical to stock upstream. Apply common cancellation independently of the portable-I/O changes, but preserve and test their manifest/features and ABI. Relocating the path crate changes the relative wawona-portable-io dependency; do not relocate without explicitly fixing the manifest path. The common stock profile currently refuses this Windows path lock by design. No Windows product support claim.
3. Agree one versioned, ordered stack: authenticated upstream archive, reviewed portable-I/O patches where required, common cancel patch, expected full tree and manifest hashes. All target-specific variants must be explicit profiles, not implicit source mutation. Prefer a shared portable tree across targets when ABI and feature tests demonstrate it.
4. Connect source materialization to existing `cargo xtask deps get src` / bootstrap entry point before making the root Cargo patch required. The standalone xtask must not require Smithay to build. Inventory all ordinary direct cargo build/test/packaging paths, CI workflows and generated project bindings; migrate and verify from clean checkouts and offline cache. Preserve root direct-cargo convenience after bootstrap. Only then commit root manifest path override and canonical source-less lock, with separate explicit profile locks if genuine target dependencies differ. Do not modify registry source checksums.
5. Cache identity must include exact upstream + ordered patches + bootstrap source + generated manifest/tree + Cargo.lock + toolchain/target/features/flags/ABI. No-op source validation hashes existing bytes; compilation/linking separately verified. A changed-content same-mtime fixture must fail closed. Keep content-compatible dependency caches separate from locally linked outputs.
6. After admission, replace disposable Web overlay with canonical bootstrap and real linked artifact verification. Each target's actual client pixels/input/native cancel gets its own gate; physical device, multitouch, IME and hardware import remain independent. Re-run the original upstream-failure/patched-pass tests, 30 Web profiles, Windows portable-I/O ABI/gates, Linux actual host/client, Android emulator and relevant Apple/watch native tests before calling convergence.

No merge and no root lock mutation in this draft. Three-host source-only workflow verifies clean independent materialization, cache reuse/offline, corruption and wrong profile refusal, actual CLI, root lock preservation, and cross-OS identical content IDs.
