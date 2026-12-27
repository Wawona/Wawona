# ASTRA-010. Catalog and routing checkpoint

The initial simulator build used Wawona 3e88c935d32c3e4518fe0cf14af35dc278767a48 and Exact 81f0fb5b55dda5f67ad267878988b08efb3db98a. The canonical verifier accepted initial-receipt.txt with the original bundle, backend and link map. This predates the route correction. It is not a launch receipt.

The subsequent code in source.txt incorporates #287 (668dd14dff568bf9edd9c330176c676ecdaeec4a) on top of #284. Reproduction from the Wawona root with EXACT_ROOT pointing to the clean #9 checkout and apps/wawona linked to this worktree's apps/wawona-exact3 follows.

    shasum -a 256 -c docs/evidence/astra-010/INPUTS
    bun apps/wawona-exact3/tests/catalog-010.ts
    python3 apps/wawona-exact3/tests/engine-010.py "$(mktemp -d)"
    bash docs/evidence/astra-010/link-tests.sh Tests/ios-xcuitest/WawonaProductUITests.swift "$(mktemp -d)"

The catalog test calls the actual TypeScript data functions with isolated serialized state. The store searches before the Contract takes up to 128 results. The unfiltered library also displays up to 128 rows. This does not test disk persistence or pagination. The ordering probe compiles the actual derived expressions with fixed rows, including opposite insertion order for equal names. The negative control removes the ID tie-break.

The route test compiles the entire product Contract, decodes its plan and opens it in Exact's CoreEngine with the iOS platform override and test text metrics. It checks an empty initial catalog input, supplies one controlled remote via the resource boundary and posts logical presses, Back and resizes. The initial inherited rotated tag arrows failed dynamic plan admission on style.rotate and style.rotate_axis. Up and Down now use text. A width hint alone kept the detail in column zero. The declared split uses a 320 point primary and a 760 point threshold. Actual host compact traits can further constrain it.

Engine results are not UIKit layout, hit testing, accessibility, or Wayland receipts. The separate MachineLibraryProbe requires a dedicated simulator with a configured remote named by WWN_PROFILE. Its assertions are pending execution. No changes to #9, #284 or the old receipts.

## Reproducing the corrected product build

Check out Wawona 176b6bdf4bcaa4f9c56ba383bd0dee56147d287c in a clean worktree. The evidence commit comes later. Use sibling framework010 at Exact 81f0fb5b55dda5f67ad267878988b08efb3db98a and bootstrap007 at 7b2667fda6fcd6c04c43add94ea7d4aefe922c4a. Exact's apps/wawona must resolve to this worktree's apps/wawona-exact3. Use staged simulator dependencies and a populated Cargo cache. The run reused the staged .deps slices and existing compiler caches. The copy step expects APFS clone support.

    export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$PATH"
    export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export EXACT_ROOT="$(cd ../framework010 && pwd -P)"
    export WWN_SMITHAY_BOOTSTRAP="$(cd ../bootstrap007 && pwd -P)"
    export WWN_SMITHAY_ARCHIVE="$(echo "$HOME"/.cargo/registry/cache/*/smithay-0.7.0.crate)"
    export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
    out="$(mktemp -d)/products"
    bash docs/evidence/astra-010/products.sh "$out"

The selected developer directory matched DEVELOPER_DIR. Xcode 27.3 (27C47), iPhoneSimulator 27.3 (24C60), Apple Swift 6.4.4. Each build is archived separately before reuse of the universal output path. The artifact lists cover the local build outputs. Full binaries, absolute-path build logs and maps are excluded from Git. Check each local archive using shasum -a 256 -c artifacts.sha256 from its own directory. A new build may produce different hashes.

## Scope of checks

For each row of contract-exits.txt run the following from Exact, substituting wawona for product and using a separate output directory per run.

    target/debug/contract build "apps/$app/app.contract" --target "$target" --json -o "$out/$target.plan"

The product exit codes match the same targets at #287. Android, tvOS and Windows fail module admission for local/wawona-present. iPadOS uses the iOS Contract. Unlisted targets were not exercised. Fieldbook fails TypeScript checking in unmodified Exact. Two text width warnings and an unreachable styling warning remain on iOS. See admission.txt for diagnostic IDs and selected messages.

The Rust data tests ran with cargo test --locked --offline -j1 -p wawona-data from a temporary copy of apps/wawona-exact3. Only the Exact dependency paths in data/Cargo.toml and logic/Cargo.toml were redirected to the pinned checkout's data/seam and logic/abi. The Swift XCTest source linked as a standalone simulator library. Neither step drove UIKit.

## Required native handoff

The resumed xcrun simctl list devices booted -j exited 1. CoreSimulatorService failed to initialize the device set with NSPOSIXErrorDomain Code=61 (Connection refused). No simulator inventory, native screenshots, physical device, or live Wayland result is claimed here.

Use a logged-in Mac execution session authorized for CoreSimulator, Xcode UI testing, Computer Use and local Unix sockets. First demonstrate stock Settings interaction and capture with a dedicated simulator. Install the verified bundle with xcrun simctl install "$udid" "$out/$target/Wawona.app" and configure a uniquely named remote profile. Set target to ios or ipados and family to iphone or ipad. Run on each matching simulator.

    TEST_RUNNER_WWN_PROFILE="$profile" xcodebuild test \
      -project Tests/ios-xcuitest/WawonaXCUITest.xcodeproj \
      -scheme WawonaProductUITests -destination "id=$udid" \
      -only-testing:WawonaProductUITests/MachineLibraryProbe \
      -parallel-testing-enabled NO CODE_SIGNING_ALLOWED=YES CODE_SIGN_IDENTITY="-"
    WWN_PROFILE="$profile" WWN_APP="$out/$target/Wawona.app" WWN_OUTPUT_DIR="$out" \
      bash scripts/run_ios_xcuitest.sh "$udid" "$family"

Capture matched stock, UIKit lab and product states with hierarchy inspection, appearance, Dynamic Type, width and orientation changes. Verify real tab selection, search placement, Add tint, filtering, sort order, Back, hidden controls and keyboard focus. Keep client frame logs, screenshots, test results and hashes tied to the installed build. Earlier session evidence belongs to its original revision.

## Comparing the packaged plan to the engine test

Use the same clean source checkout and Exact pin as the builds. The two cmp calls check the actual files consumed by each product against the independently compiled engine test outputs. The import list is static evidence only. A linked class may never appear in the live hierarchy.

    replay="$(mktemp -d)"
    python3 apps/wawona-exact3/tests/engine-010.py "$replay"
    for target in ios ipados; do
      app="$out/$target/Wawona.app"
      cmp "$replay/ios.plan" "$app/hello.plan"
      cmp "$replay/app.ibc" "$app/app.ibc"
      xcrun nm -u "$app/Wawona" | grep -E 'OBJC_CLASS_\$_UI(TabBarController|NavigationController|SplitViewController|SegmentedControl|SearchController|SearchBar|Menu|Button)$' | LC_ALL=C sort -u
    done

## Build result

products.sh exited 0. Both commands produced the same 17,020,656 byte universal arm64 simulator executable with minimum OS 17.0. Each archived bundle passed the canonical verifier again after both builds. Each had its own backend archive and map hashes. Both maps contained 695 Wawona archive members including 194 Smithay members. Strict signature checks, bundle-only US keymap compilation, archived file hashes and both engine comparisons passed for each. The source has two Wayland presentation sites. Live touch, resize, cancellation and restart remain unverified on this revision. The simulator-only common-cancel profile and these receipts establish no iOS 15 or physical-device support.
