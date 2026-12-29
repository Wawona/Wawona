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
