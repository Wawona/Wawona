# ASTRA-019. Landscape sidebar and search clearance

Dedicated iPhone 17 simulator, iOS 27.2, 874 by 402 points in landscape, 3x, Xcode 27.3, simulator SDK 27.3. The synthetic North and Test profiles have open tab fixtures. The test uses those two profiles and changes their pin state, so use a dedicated seeded simulator. No client session is started. The minimum remains 17.0 on these simulator builds.

## Reproduction

Use the clean product commit named by product in each build directory's Wawona.app.astra-receipt. Use the matching framework checkout named by framework, with apps/wawona resolving to this product's apps/wawona-exact3. E names this evidence directory, OUT is a new path, UDID is the simulator, and N is the build number.

```sh
set -eu
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$E/build$N/build$N.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
app=$(xcrun simctl get_app_container "$UDID" com.aspauldingcode.wawona.exact app)
(cd "$app" && shasum -a 256 Wawona hello.plan app.ibc Info.plist) >"$OUT/installed.sha256"
(cd "$OUT/ios/Wawona.app" && shasum -a 256 -c "$OUT/installed.sha256")
for theme in light dark; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/rail.sh" "$OUT/rail-$theme" "$UDID"
  bash "$E/insets.sh" "$OUT/insets-$theme" "$UDID"
done
```

The tests append their XCTest cases to separate working copies of the existing product UI test runner. Test logs are extracts. Each exit file preserves xcodebuild status. Run python3 verify.py and shasum -a 256 -c SHA256SUMS inside this directory to check archived data. The verifier distinguishes expected diagnostic failures from successful tests.

## Run 43

* Rail019 exited 65. The hierarchy switched to compact controls but the detail Focus action stayed at x=384 instead of moving at least 100 points left. Compare full.png and zero.png. The paired toolbar controls stayed at x=740 and 796.
* Probe019 exited 0 for data collection only. Run probe.sh with the same arguments as rail.sh. On probe.png use xcrun lldb -b -p "$PID" -s "$E/split.lldb" on the simulator Wawona process from probe.txt. Touch done in the probe output after detach. width43.txt records the public UISplitViewController properties. UIKit retained an actual width of 364 while the minimum and preferred widths were both 156.
* Insets019 exited 65. At the bottom, Dependencies occupied y=332.7 to 384.7. The field occupied y=342 to 370. XCUITest reported a hittable row, but tapping it left Display selected. See end.png and selected.ax. The remaining gap checks did not execute after that assertion.

## Run 44

In full mode UIKit owns the split. Compact mode reuses the two mounted navigation controllers as siblings. The host subtracts the real horizontal safe areas before sizing the rail, adds the leading inset on its actual side and restores the standard split on expansion. Contract state is local to the window. No alternate profile store or detail route is created.

The private content in Messages was not opened or copied. The sanitized geometry study supplied for comparison shows 49.1% full and 17.8% compact. On this specific iPhone the primary measured 364 / 874 (41.65%) full and 156 / 874 (17.85%) compact. The usable part after the 62 pt left inset shrank from 302 to 94 pt. The detail gained 208 pt, or 624 physical pixels. These are measurements of this setup, not prescribed Apple ratios. Run 44's two-letter buttons are an intermediate visual treatment. The magnifier expands the column and the tester then taps the search field.

The light rail run exercised zero pins, North alone, selected unpinned Test alongside North, two pins, reselecting North, Settings and return, search and keyboard clearance, portrait tabs, rotation with North selected, unpinning, re-expansion and system Back. It exited 0 in 217.771 s with two 60 s animation notification waits at the final portrait transition and Back. These waits are still a performance investigation. No idle timeout was shortened.

Insets019 light exited 0 in 30.016 s. The visible 52 pt Dependencies row ended 24.3 pt above the resting field and 31.3 pt above it after keyboard dismissal. Tapping it marked Dependencies selected and changed the detail title to Dependencies. The active search capture is a filtered result during keyboard transition, not an unfiltered end-of-scroll measurement. The top scroll edge still needs visual review.

Dark Rail019 executed in 96.030 s and exited 0. The unpinned capture in this run is rejected. The bar had resized while the previous row width was still 302 pt and Focus was momentarily at x=540. The subsequent tests require the row to be selected and inside the primary column with the detail action in its new position before capture.

## Run 45

Named019 exited 65. Single-letter native buttons with captions fit, but a full-height rail under the navigation bar positioned the search action at y=420 on a 402 pt screen. The failure was a hit test, before any keyboard assertion. See returned.ax. Do not use this version for search.

## Run 46

Run native.sh for each appearance with product 8df14ed736f04ce24aa9ad723bfdc19ce46220d9 and Exact 766c0c36a2cb98fcbc9060ce751ad53558841ee8. Native019 exited 0 in light (109.539 s) and dark (106.672 s). One search controller switches placement. The compact Search button is at (60,338), 36 by 36 pt. Both runs restore North selected, both profiles unpinned and portrait Back. Appearance returned to light after the dark run. These captures predate the revised Add placement and inline titles.
