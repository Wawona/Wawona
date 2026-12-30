# ASTRA-021. UIKit list projection

Dedicated iPhone 17 simulator, iOS 27.2, 402 by 874 pt at 3x. Build using the source and framework IDs in buildN/Wawona.app.astra-receipt. The framework apps/wawona link resolves to apps/wawona-exact3 in the product. Use the dedicated North and Test open-tab fixtures, both unpinned. Content is synthetic. The product uses its normal Contract and bridge. No live guest was started.

## Reproduce

E is the path to this evidence directory. OUT must be new. UDID names the dedicated simulator. Run from the matching Wawona checkout. EXACT_ROOT names the matching framework checkout.

```sh
set -eu
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$E/build$N/build$N.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
app=$(xcrun simctl get_app_container "$UDID" com.aspauldingcode.wawona.exact app)
(cd "$app" && shasum -a 256 Wawona hello.plan app.ibc Info.plist) >"$OUT/installed.sha256"
(cd "$OUT/ios/Wawona.app" && shasum -a 256 -c "$OUT/installed.sha256")
xcrun simctl ui "$UDID" appearance light
bash "$E/run.sh" "$OUT/light" "$UDID" rows
```

With build 50 or newer run the independent fixture once with `bash "$E/run.sh" "$OUT/fixture" "$UDID" fixture`. This compiles the same ListRows.swift into a test runner and exercises two synthetic list items, selection, content replacement, disabled dispatch and detach. No second app UI. It does not prove the same cell instance was reused. The product test runs separately. Each hierarchy capture waits for LLDB detach before the next interaction. Only the simulator product process verified by bundle path is inspected. Stock Settings is captured through XCTest including its public accessibility hierarchy.

## Findings

Build 49 baseline exited 0 in 64.742 s. Stock Settings shows 370 by 52 pt ordinary cells at x=16. Portrait Machines has the same outer width and a 54 pt two-line row. On the primary stack both lists are 270 pt wide, but labels start at x=126 and x=120. The hierarchy shows SceneControl and PlainTypographyLabel.

Build 50 fixture exited 0 in 0.467 s. Rows021 exited 65 in 30.259 s. A separate simctl screenshot during the failed wait and a hit test at (196,202) showed UIListContentView, the list cell and UICollectionView. Both original controls were hidden. The scene accessibility walk continued to expose the old controls. A fixture result is insufficient to establish product interaction.

Build 51 delegates both the automation and accessibility subtree to the mounted collection. Rows021 light exited 0 in 51.773 s. The hierarchy includes UICollectionViewListCell class checks and UIListContentConfiguration. Both sidebar text origins are x=128. The light portrait capture is rejected. The second label is only 3.67 pt high in each 54 pt row. The verifier requires this negative observation alongside the touch result. A successful interaction alone is insufficient.

The Swift file in the independent fixture is compiled from the pinned Exact tree, not a duplicate UI. The framework selects the file in apple/tool/src/build/window_hooks.rs. Scene actions retain identity and generation. Qualifying grouped actions with a leading symbol and one or two labels feed a non-scrolling native collection for the section. Exact retains the outer scroll owner. The hidden source controls are still the scene dispatch targets. Other row content uses its existing presenter. The native code reads no Wawona IDs or machine records.

Dark Rows021 also exited 0 in 48.590 s. The build 51 interaction suite (ownership.sh, separate output directory per appearance) exited 0 in light in 97.878 s and dark in 99.475 s. Its row lookup uses the original scene identifier across native element types. The hierarchy test separately requires a real cell. Both runs used the same installed app. The suite covers selection, pin filtering, navigation, search, rotation, Back, Add and Edit cancellation. It does not validate live client traffic. These interaction results do not waive the portrait subtitle defect.

## Build 52 checkpoint

Product 62a5bcdca735f2a9005786e11b4e6c7ee58dc0b4 pins Exact 1d4386c33b6d63cf9bb9892f963dd0c0549797b3. The content configuration preserves horizontal margins and budgets vertical margins after measuring both font line heights and interline padding. Canonical build, signature verification, install and all four installed artifact hashes succeeded. CellFixture021 exited 0 in 0.971 s. The fixture is a reuse check. It does not measure portrait subtitle height.

The local driver stopped with exit 4 on the memory pressure check before Rows021. pressure52.log records the kernel pressure level before installation, fixture and product UI respectively. The dedicated simulator was shut down. No build 52 product screenshots or interaction results are claimed. Run the paired rows tests when resources permit. The hierarchy probe now records UILabel height and sizeThatFits. The default checker verifies the archived evidence only. Run python3 verify.py --accept-52 to additionally require native product captures in both appearances with label heights within one physical pixel of the single-line fitting height and subtitle height at least 15 pt. This gate is expected to fail until the captures exist.

To prepare a new archive use a scratch directory containing a copy named proof of this evidence directory and a sibling named modern-rows-light-52 for the corresponding run.sh output. Copy test.log and exit from that output to modern-rows-light-52.log and modern-rows-light-52.exit in the scratch directory. Repeat with dark. From the proof directory run `python3 extract.py modern-rows-light-52 modern-rows-dark-52`, then `python3 verify.py --accept-52`. Review the original images before publication.
