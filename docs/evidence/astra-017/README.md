# Detail toolbar and empty-filter retention

Use the iPhone 17 simulator running iOS 27.2, landscape 874 by 402 points at 3x, Xcode and simulator SDK 27.3. A seeded North and Test catalog with open-tab fixture labels is required. The test pins and unpins North. No remote workload is started.

The shared Exact UIKit host transfers the original primary bar action and the alternate tab destination to the secondary navigation item. Pin and Edit remain contextual. The original tab controller, navigation stacks and search controller stay in use. Compare ../astra-016/modern-phone-light-37/machines-rest.png with the corresponding run 39 capture.

* Run 38 moved Add and Settings out of the primary. Typing Northzzz emptied the catalog and removed the inspector. The strict test exited 65. See modern-phone-light-38/empty.png.
* Run 39 uses the unfiltered library for the inspected profile. Empty search keeps North while the catalog still holds its ID. Hide Sidebar remains at x=314, Pin at 624.7, Edit at 680, Add at 740 and Settings at 796 points. These are accessibility frames. The native 36 point button frames do not establish the boundary of the entire interactive area. XCUITest taps both global actions.
* The edit form omits its empty hint. Connection starts at 378.3 points instead of 418.3 on run 36. Portrait helper copy remains clipped after Linux in this run. A complete accessibility label does not prove visual wrapping.

Use a clean checkout at the product commit in build39/Wawona.app.astra-receipt and point EXACT_ROOT at the exact framework commit in that file. E is this evidence directory, OUT is a fresh output path, UDID is the dedicated seeded device from the previous phone checks.

```sh
export CARGO_BUILD_JOBS=1 WWN_APPLE_SMITHAY=common-cancel
bash "$E/build39/build39.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
for theme in light dark; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/phone.sh" "$OUT/$theme" "$UDID" || exit $?
done
python3 "$E/verify.py"
```

The shared.sh compiler comparison uses the same Exact tool on product 26df38c0 and run 39. Both admit iOS, macOS, Linux and Web and reject Android, Windows and tvOS for missing local presenter modules. These are compiler checks, not product launches. Web reads the navigationPresentation binding directly, so it gets the original modal request. The native push override preserved the tested Android and Linux host flags but missed the desktop macOS branch at compact width. See route39.log.

The compact rail, zero-profile launch, assistive technology, real saves, older OS releases, iPad and desktop interaction remain separate checks.

route39.log uses route-check.sh on the pre-015 and run 39 plans in that order. This probe uses the shared Rust engine with a 390 by 844 deterministic measurement fixture and host platform flags. It does not launch those operating systems. The Web renderer reads the authored modal binding separately from these engine flags.

## Editor and persistence checkpoint

Run 40 uses product 0a37a324c8f1bf38bd9c64562cb73e8d9a6026d2. Run 41 uses 057ca8ed5ab361722f306ea2a6c07f2b22d7a1a8. Both pin Exact 1ed67d1ba8af58e07ad98738d029d68ea693a7b3. Repeat the commands above with the matching build directory and script. plan.sha256 records the archived plan checked against the installed bundle. Run 40 recorded two animation notification waits in the dark run. The test completed without suppressing those waits.

Run 40 restored push for the compact desktop editor. route40.log and route41.log compare the same baseline and candidate plans at widths 390 and 1280. Run shared.sh for the baseline and candidate, then route-check.sh with a fresh output directory followed by both iOS plan paths. The same Android, Windows and tvOS presenter admission failures remain in shared41.log. No other platform launch is inferred.

On a disposable seeded simulator with the run 40 build, run bash "$E/save.sh" "$OUT/save" "$UDID". Save017 tries an invalid name, checks disabled Save, cancels and relaunches. It saves North17, checks that name after relaunch, changes it back to North and checks another relaunch. This tests cancellation and persistence. It does not inject a storage failure.

Fit017 opens the portrait Add sheet. Run bash "$E/fit.sh" "$OUT/fit" "$UDID". While fit.png is present, attach xcrun lldb -b -p "$PID" -s "$E/label.lldb" to the simulator product PID in fit.txt and touch "$OUT/fit/done" after detach. The runner closes the sheet after a bounded wait. The live label diagnostics are a separate measurement.

| Run | Font size (pt) | Width (pt) | Height allocated / required (pt) | Visible last word |
| --- | ---: | ---: | ---: | --- |
| 40 | 17 | 330 | 18 / 36 | Linux |
| 41 | 13 | 330 | 18 / 18 | desktop. |

The original accessibility value contained the entire sentence in both runs. The explicit Exact footnote token aligns this text with its grouped footer. The control is still a UIKit label. Compare modern-fit40/fit.png and modern-fit41/fit.png at 1206 by 2622 pixels. The 13 point value was measured at the default Large content size.

## Layout audit

The submitted 2048 by 943 image is a resized reference, with an unknown original screen scale. Approximate image coordinates put the divider at x=801, the plus center at x=613 and the sidebar toggle at x=733. The plus lived in the primary column while the gear was in a floating bottom tab bar around y=853. Pin and Edit had individual content backgrounds. The space from the bottom of the scope selector at y=363 to the first row at y=484 was about 121 pixels. The white row did not visually distinguish selection from other white content. An image cannot identify a UIKit class.

In the run 41 light capture at 2622 by 1206 pixels, divide by 3 for points. The left safe inset is 62 pt. The usable primary column is 302 pt, ending at x=364. All and Pinned occupy y=78 to 122 and the first 54 pt row starts at y=122. North is marked Selected. The 44 pt filter and the selected row share a right edge at x=348. Pin and Edit have one contextual group. Add and Settings center at (758,46) and (814,46), or (2274,138) and (2442,138) pixels. Only Hide Sidebar remains in the primary bar at (332,46). Focus and Stop have 70 by 44 and 60 by 44 pt accessibility frames. Search moves from y=342 to y=178 on activation, ending 16 pt above the reported keyboard frame. Portrait retains one 83 pt native tab bar.

The stock Files capture in ../astra-012/rotation/stock/browse-wide.png illustrates contextual grouping and an inline title. Files keeps top search and bottom tabs in that state. Wawona's landscape split, bottom search and main-view Add/Settings order are product decisions. Apple's guidance covers [toolbar groups](https://developer.apple.com/design/human-interface-guidelines/toolbars), [button hit regions](https://developer.apple.com/design/human-interface-guidelines/buttons) and [system text styles](https://developer.apple.com/design/human-interface-guidelines/typography). These are separate from the product's specific placements.

## Dynamic Type and control hierarchy

On the same run 41 installation, simctl reported large. Changing to extra-extra-extra-large grew the UILabel from 13 to 19 points. At 330 pt available width, the intrinsic single line would be 419.7 pt. UIKit needed 48 pt and Exact allocated 48 pt. The two lines in modern-fitXL41/fit.png show the full sentence. The simulator setting was restored on exit. This tests XXXL, not the separate accessibility categories.

The probe commands below require an authorized local debugger and the same dedicated simulator, fixture and orientation. Set E to the evidence directory. Use separate new output paths.

```sh
set -eu
initial=$(xcrun simctl ui "$UDID" content_size)
trap 'xcrun simctl ui "$UDID" content_size "$initial"' EXIT
xcrun simctl ui "$UDID" appearance light
xcrun simctl ui "$UDID" content_size large
bash "$E/measure.sh" "$OUT/bounds" "$UDID" bounds
xcrun simctl ui "$UDID" content_size extra-extra-extra-large
bash "$E/measure.sh" "$OUT/xxxl" "$UDID" fit
```

The first debugger probe produced y=0 even for the Focus center at y=112. Its XCUITest completion alone would have been misleading. Discard that hit map. The follow-up uses explicit CGPoint structures and independently walks the window's controls. No event is synthesized by the debugger.

Probe 42 reused build 41 and checked the installed executable, plan, bytecode and Info.plist again. The bounds screenshot and AX data identify the centers on this specific 874 by 402 pt window. bounds.lldb asks UIWindow to hit-test each one-point cell center in a 44 by 44 pt square around each toolbar center. All 1,936 samples per control reached that control or a descendant. This is a point-routing measurement on one simulator, not 5,808 physical taps or an estimate of maximum touch area.

| Control | Center in pt | AX size in pt | Routed samples |
| --- | --- | --- | --- |
| Hide Sidebar | 332, 46 | 36 by 36 | 1936 / 1936 |
| Add Machine | 758, 46 | 36 by 36 | 1936 / 1936 |
| Settings | 814, 46 | 36 by 36 | 1936 / 1936 |

The accessibility snapshot and UIKit view walk agree on bar button frames. Focus and Stop are Exact SceneButton subclasses of UIButton with configurations. All and Pinned use RadioSegments, a UISegmentedControl subclass. The search point hits the UIKit search text field. The selected catalog row is an Exact SceneControl, so this evidence does not establish UITableViewCell selection behavior. Runtime class names in bounds42.txt are observations only. The debugger uses public UIView and UIControl APIs.
