# Apple simulator receipt admission

This lane tests source and artifact binding, not simulator runtime. It cannot promote the release ledger, proof matrix, or physical hardware status. The Apple runner must produce a fresh receipt and raw files. Existing historical screenshots and reports are not admissible substitutes.

Run from the Wawona checkout with the Git root, relative receipt path, two actual clean source checkouts, and artifact directory:

```sh
cargo run --locked --manifest-path verification/lab/Cargo.toml -- verify-apple-receipt . receipt.json /path/to/product /path/to/exact /path/to/artifacts
```

The receipt is JSON with schema 1 and classification `apple_simulator_development_receipt`, `release_claim:false`, `physical_device:false`. The following are required (all digests lowercase SHA-256, all Git commits full lowercase 40-hex):

| Field | Required value |
| --- | --- |
| profile | target ios or ipados, kind simulator, model, runtime, udid |
| sdk | platform iPhoneSimulator, xcode_version, version, deployment_target |
| source | product, exact, integration_manifest_sha256, contract_sha256, runner_sha256, client_sha256, ui_test_sha256, host_app_sha256 |
| execution | six roles below, each with argv array, expected_exit 0, observed_exit 0 |
| lifecycle | first_socket, second_socket (different), first_socket_before:true, first_socket_after:false, second_socket_before:true, second_socket_after:false, worker_cleanup:true |
| artifacts | each of eleven roles below gives relative path, bytes (positive integer), sha256 |
| reported_center_rgb | red [235,52,52], green_touch [40,200,90], blue_rotated [45,110,245], purple_restart [165,75,225] |

The five tracked source files are `apps/wawona-exact3/app.contract`, `scripts/run_ios_xcuitest.sh`, `Tests/ios-xcuitest/wl_shm_handshake_client.py`, `Tests/ios-xcuitest/WawonaProductUITests.swift`, `Tests/ios-xcuitest/HostApp.swift`. The product's `exact3-integration.toml` must declare the exact checked-out framework commit.

Execution roles: build (cargo, produced_app_sha256), install (xcrun simctl install, installed_app_sha256), runner (run_ios_xcuitest.sh), xcodebuild_test (xcodebuild test, tested_app_sha256 and produced_xcresult_sha256), client_full and client_restart (python3 and produced_receipt_sha256). Each identity must match the appropriate raw artifact.

Artifact roles: app_bundle and xcresult (ZIP), runner_log, client_full and client_restart (raw JSON), machines, red, green_touch, blue_rotated, stopped, purple_restart (PNG). The actual Python client reports distinguish full and restart, named sockets, empty errors, ordered frame labels and RGB, distinct positive buffer IDs, nonzero dimensions, measured frame and release times, and actual touch-down/motion/up + resize configure for the full lifecycle. A new producer must generate these fields from observed events rather than retrofit historical JSON. All paths are bounded, hashed, and checked for escape, with no extraction or execution. PNG and ZIP headers are checked; screenshot pixels and archive contents are not independently decoded by this verifier. A declared exit status is not authenticated execution provenance. A green binding receipt still requires independently inspecting the real runner output/images and device evidence.

The unit fixture is synthetic and intentionally exercises malformed, mismatched and incomplete input; it is not device evidence. Until the actual Apple harness produces admissible fresh results, the lane remains blocked at runtime.
