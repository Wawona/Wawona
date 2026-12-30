# Apple simulator receipt admission

This lane tests source and artifact binding, not simulator runtime. It cannot promote the release ledger, proof matrix, or physical hardware status. The Apple runner must produce a fresh receipt and raw files. Existing historical screenshots and reports are not admissible substitutes.

Run from the Wawona checkout with the Git root, relative receipt path, two actual clean source checkouts, and artifact directory:

```sh
cargo run --locked --manifest-path verification/lab/Cargo.toml -- verify-apple-receipt . receipt.json /path/to/product /path/to/exact /path/to/artifacts
```

The current receipt is JSON with schema 2 (schema 1 interpreter-based receipts are historical, not admissible as current evidence) and classification `apple_simulator_development_receipt`, `release_claim:false`, `physical_device:false`. The following are required (all digests lowercase SHA-256, all Git commits full lowercase 40-hex):

| Field | Required value |
| --- | --- |
| profile | target ios or ipados, kind simulator, model, runtime, udid |
| sdk | platform iPhoneSimulator, xcode_version, version, deployment_target |
| source | product, exact, integration_manifest_sha256, contract_sha256, runner_sha256, client_sha256, client_manifest_sha256, client_lock_sha256, ui_test_sha256, host_app_sha256, execution_product_checkout, client_path, client_manifest_path, client_lock_path |
| execution | seven roles below, each with argv array, expected_exit 0, observed_exit 0 |
| lifecycle | first_socket, second_socket (different), first_socket_before:true, first_socket_after:false, second_socket_before:true, second_socket_after:false, worker_cleanup:true |
| artifacts | each of thirteen roles below gives relative path, bytes (positive integer), sha256 |
| reported_center_rgb | red [235,52,52], green_touch [40,200,90], blue_rotated [45,110,245], purple_restart [165,75,225] |

The seven tracked source files are `apps/wawona-exact3/app.contract`, `scripts/run_ios_xcuitest.sh`, `xtask/src/bin/wwn-shm-handshake.rs`, `xtask/Cargo.toml`, `xtask/Cargo.lock`, `Tests/ios-xcuitest/WawonaProductUITests.swift`, `Tests/ios-xcuitest/HostApp.swift`. The product's `exact3-integration.toml` must declare the exact checked-out framework commit.

Execution roles: build (cargo, produced_app_sha256), install (xcrun simctl install, installed_app_sha256), runner (run_ios_xcuitest.sh, owned_proof_dir), xcodebuild_test (xcodebuild test, tested_app_sha256 and produced_xcresult_sha256), client_build (cwd, exact `cargo build --locked --manifest-path <xtask/Cargo.toml> --bin wwn-shm-handshake --target-dir <path>`, produced_client_sha256 and produced_build_log_sha256), client_full and client_restart (captured `wwn-shm-handshake`, executed_client_sha256 and produced_receipt_sha256). The declared absolute, lexical-normal execution checkout, build cwd, Cargo manifest, lock and Rust source must anchor to the same checkout; the actual clean verification checkout supplies the separately hashed source bytes. The runner-owned absolute proof directory must be the immediate parent of both captured executable and output files, with its private sync subdirectory; no traversal, bare filenames or suffix-only matches. Both client commands must declare the same executable and private sync directory, distinct lifecycle sockets and output paths, the corresponding `--mode full`/`restart`, and the corresponding output artifact basename. Each identity must match the appropriate raw artifact.

Artifact roles: app_bundle and xcresult (ZIP), runner_log and client_build_log (raw logs), client_executable (raw 64-bit thin native x86_64 or arm64 Mach-O MH_EXECUTE with complete header, bounded aligned load-command count and size contained in the file, named `wwn-shm-handshake`), client_full and client_restart (raw JSON), machines, red, green_touch, blue_rotated, stopped, purple_restart (PNG). The actual locked Rust client reports distinguish full and restart, named sockets, empty errors, ordered frame labels and RGB, distinct positive buffer IDs, nonzero dimensions, measured frame and release times, and actual touch-down/motion/up + resize configure for the full lifecycle. A new producer must generate these fields from observed events rather than retrofit historical JSON. All paths are bounded, hashed, and checked for escape, with no extraction or execution. PNG and ZIP headers are checked; screenshot pixels and archive contents are not independently decoded by this verifier. The runner copies the built Rust executable into its owned proof directory, runs Cargo from the identified source root, records checkout/source paths, build cwd, owned proof directory and build/client command lines, and verifies its hash before and after each invocation. Preserve that executable, build log and actual runner log for the external receipt producer. A declared exit status or matching binary hash is not authenticated execution provenance; executable contents are not independently verified beyond their format and digest. A green binding receipt still requires independently inspecting the real runner output/images and device evidence.

The unit fixture is synthetic and intentionally exercises malformed, mismatched and incomplete input; it is not device evidence. Until the actual Apple harness produces admissible fresh results, the lane remains blocked at runtime.
