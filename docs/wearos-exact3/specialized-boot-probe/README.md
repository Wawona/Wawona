# Exact native wearable immutable-host-identity regression (review candidate)

**Not executed. No APK rebuild, no re-signing, no emulator invocation, no remote publication.** This is a test-only harness proposal plus exact independently verified two-line production correction.

## Immutable inputs
- Exact original common source: 34b6bdd0844614c1d1b2f3e18082626dde09ec5a.
- Actual signed host stock source tree: 4d4c6d36070de7399cb65ab62c7bd7c5dc3cb6b0.
- Exact stock host checkpoint: Actions run 52607963194 artifact 18183426371, ZIP SHA256 842d6b6fe43bca34fa35f333abd46c7d4bd0315b65c84796d9dc8dccb93f8813; verify full checkpoint.sha256 and root tree. The archived stock-host.patch SHA256 is 59eff9139171a6601e2806ef82bf827cfe55de8069c2010a0aa5218d82a56ef5.
- Actual Wawona source 4c0c672e8a97a38c6e808922c1898a8725791df4, captured app.plan SHA256 d2682e527ec4293455fb8b74f54110572068fe0e90d233f6ddb0fffdf3f93732, app.ibc SHA256 adfc4bb8619e279a8a9ce990a3fe6f408273d6ecc458ec5e2e5e9d58f03fa2d6.
- Correction diff SHA256 43505a6db9de1ef460fed6614c333746ce35dd47b4ea71e7f15433a41144ff6d. Corrected exact product source tree c6e917380aa29140d4f900f40a2b0b53305cc1a6. Every modified original blob was independently reconstructed, its exact original full tree hash matched, and only the two specified blobs changed.
- Accepted original signed package SHA256 5d55ca88cbdc0a21fde249df1568ed04cc4f531c18fe56ba17b3f4afa049a9e1. Runtime failure is not package failure. Archive in Library contains executable verifier, official SDK receipts, and actual failed round screenshot.

## Why this is the correct regression
`--has-page` in `engine/core-link/src/bin/exact-core-link.rs` only queries `reads_window_visibility`. `build.sh` sets `exact_page` for that lifecycle feature, independent of host identity. Actual product exports zero PageNative methods; actual watch feature and conservative physical inset are correct. Earlier hostless test had `not(exact_core_product)` true and therefore missed the failure. Android target is required: Linux target falls back to Linux platform, so it cannot prove Android vs Wear.

## Bounded execution proposed
1. Verify and restore exact checkpoint and source including previously omitted public hidden source files, using the already independently successful checkpoint replay from run 52621114545. Stage archived patch, verify `git write-tree` equals original stock tree. Restore official SDK and toolchain versions used by the original canonical build. Use the existing public free runner only.
2. With absolute paths, run `python3 prepare_probe.py "$exact" "$checkpoint" "$out"` in the isolated source checkout. It copies the test-only example/module, temporarily patches canonical build staging to reuse exact retained Plan/IBC, then inserts the diagnostic hook after unchanged production selection/link emission.
3. Run the actual canonical host command with original checkpoint provider/resource/SDK metadata and same official toolchain:
```sh
export EXACT_PRODUCT_PROBE_CHECKPOINT="$checkpoint"
export EXACT_PRODUCT_PROBE_OUT="$out"
bash "$exact/android/hybrid/build.sh" "$checkpoint/app" --core --abi x86_64 --profile host-dev \
  --gradle-host-export "$RUNNER_TEMP/never-exported" \
  --gradle-sdk-input "$checkpoint/sdk-input-metadata" \
  --gradle-binding-input "$checkpoint/binding"
```
Use the original authorized SDK/admission provisioning if needed, never invent a substitute. The temporary hook requires actual product links, `has_page=0`, `has_ibc=1`, preserves exact canonical Rust flags and cargo features, then builds only the native diagnostic executable for baseline and fixed trees, with incremental target reuse. The second build stages only the approved two-line correction into the Git index (test-only instrumentation is not staged). Both are built from the exact captured Plan/IBC, target x86_64-linux-android and check their own compile-time cfg. The hook exits before any normal cdylib/APK packaging, Java/Kotlin build or signing. Preserve tool output and exact input/flag/tree hashes. If a staging problem occurs, stop and report; no blind retries.
4. Boot one real official x86_64 Wear emulator using existing #265 setup, verify device features/config, then run `bash verify_probe_on_emulator.sh "$out" emulator-5554`. Push two diagnostic Rust ELF executables and original Plan/IBC only, no APK, no product install. Both Android control and Wear branches use identical 160dp geometry. The same assertion suite must pass both Android controls on original code and fail both original Wear cases specifically with the observed wrong header/route. The corrected tree must pass both identities and boot modes, assert actual positive-size semantic list role/real rows, and check direct route denies absent or invalid-generation provider; no Start/native surface. The harness never publishes ready true.
5. Retain probe receipts; qualification is only product-specialized Rust scene/host-fact regression. Not native Compose paint, shape-aware scroll, full APK acceptance or Wayland. If corrected identity works but shared list geometry remains zero or model refuses another gate, report that separately and stop. Only after independent proof should a genuine new product APK build be coordinated.

All diagnostic source is test-only and reuses canonical real Rust scene and app logic, no parallel renderer or fabricated UI.
