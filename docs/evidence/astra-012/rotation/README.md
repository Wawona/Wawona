# ASTRA 012 native rotation investigation

The simulator runtime was iOS 27.2, on arm64 using Xcode 27.3 (27C47), iPhoneSimulator SDK 27.3. Each candidate used one universal archive. See the product and framework commit IDs in each Wawona.app.astra-receipt and the link, binary and library hashes in artifacts.sha256. Minimum OS in these simulator builds is 17.0. No physical device or iOS 15 result.

## Reference

The stock captures are fresh simulator runs. Files Browse rotated at 874 x 402 points and remained one column. Settings stayed portrait when the device turned, so stock.log reports failure. These are system controls for comparison, with different content. No supplied personal images are included.

## Pro Max at 440 x 956 points

1. The first candidate used the framework at 81248f85. The test saved North with Work, then tapped the Pinned and All child buttons. Rotation hit CALayerInvalid. The corresponding product link map resolves the throw into ensureTabController. A split inserts wrapper views between the tab slot and the navigation controller. The mount must reject all descendants of the tab view.
2. The second candidate used ddcdb88c. The column test reached the selected inspector at 956 x 440. The row and Edit were both hittable. Search was missing and the test exited 65. Portrait showed search behind the tabs. The live session reached red and green. The attached blue frame occupied the primary column, so the fixed center probe correctly failed white. No pixel criteria were relaxed. A separate native StopProbe exited 0 and the socket disappeared.
3. The next revision resolves header ownership from the scene before attaching tabs and suppresses the automatic empty detail for a root explicitly requesting no navigation bar. This retains the selected-detail path. See the individual test exits before relying on this revision.

The blue frame is from a local Mac test client using the simulator socket. No external remote login or iOS container execution is implied.

## Third candidate

On iPhone 17 Pro Max, CatalogSetup created North (pairing helper, Work) and ProductColumns012 exercised Pinned, All, selection and rotation. Both passed. See third/columns.log and role excerpts from XCUIApplication.debugDescription. The automation permits scrolling. Before scrolling, the first row begins at y=354.3 and ends at 408.3 in a 440 point window. The sort direction wraps to a second line. The large title disappears in portrait.png, although it is present in saved.png. The selected inspector has a separate search column but lacks the desktop information hierarchy. Rotation and navigation are separate from visual acceptance.

A later preflight on this same simulator rejected an existing socket before any test ran (exit 1). No manual unlink. The separate fresh iPhone 17 uses the same signed executable and a new catalog.

## Reproduction

Use the product and Exact commits in third/Wawona.app.astra-receipt in clean sibling worktrees. Point EXACT_ROOT to that Exact checkout with apps/wawona linked to apps/wawona-exact3 in the product checkout. Keep this evidence directory outside those checkouts as EVIDENCE. With the dependency slice staged, run from the clean product root on the indicated Xcode. Use a new OUT path and a dedicated booted simulator UDID with an empty catalog.

```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$EVIDENCE/third/build3.sh" "$OUT"
app="$OUT/ios/Wawona.app"
bash apps/wawona-exact3/tests/engine.sh "$OUT/replay" "$app"
xcrun simctl install "$UDID" "$app"
bash "$EVIDENCE/runner/run.sh" "$OUT/rotation" "$UDID"
WWN_APP="$app" WWN_INSTALLED=1 WWN_OUTPUT_DIR="$OUT/live" WWN_PROFILE=North bash scripts/run_ios_xcuitest.sh "$UDID" iphone
```

For the dedicated live run use only CatalogSetup from the runner on a fresh installation. The two simulators were tested separately.

## Live client on iPhone 17

third/live exit 0. Each center sample matched its preset RGB target with a declared tolerance of 2 per channel. Red (235, 52, 52), drag green (40, 200, 90), host configure 750 x 360 and blue (45, 110, 245), then a new client on a distinct socket with purple (165, 75, 225). Both paths unlinked after Stop. The registry allowlist check passed on both connections. The full client records drag, pinch, zero letterbox events and three releases. This lane does not establish cancellation.

The blue screenshot caught the rotation animation. It records the acknowledged frame, not settled landscape geometry. The bottom tabs overlap the session. No visual acceptance is claimed.
