# Landscape phone search

iPhone 17 simulator on iOS 27.2, 874 by 402 points landscape, 3x. Xcode 27.3, SDK 27.3. See build folders for the exact product, framework, link map, Swift host and installed app evidence. The 17.0 deployment target did not change. North and Test are seeded records. These tests exercise presentation, with no new remote session claim.

The shared UIKit host uses UINavigationItem.searchBarPlacementBarButtonItem and the existing UISearchController. The native toolbar receives its existing projected image action. The split respects the tab controller content guide and keyboard layout guide. No duplicate search field, keyboard, root navigation or Wawona-specific overlay was introduced.

The stock reference came as geometry only. No Messages content was retained. The field spans about 61.9% of the reference width while active. These are relative measurements. XCUITest reports the inner text field, which is smaller vertically than the glass capsule. The system prediction strip is separate from the AX keyboard, so frames.py accounts for both. The open query and actual keyboard are visible in the typed captures.

* Run 27 showed the actual UIKit toolbar and expanded field. Add intersected the first tab by 12.3 points. The test asked for Cancel where UIKit labeled the native control close. Exit 65.
* Run 28 kept the toolbar above the 64 point root tab band. The active field was 538 points wide (61.6%). North and Display stayed selected, Test and Input filtered out, and close restored the catalog. Light and dark tests exited 0. The rotation capture still showed search at y=78 and Add at y=274. The original test omitted that assertion.
* Run 29 restored integrated placement on rebinding. The corrected search frame began at y=278 on rotation with Add centered alongside it. A new portrait Back check failed waiting for a hittable Add. Exit 65. The earlier active frame shows a 44 point prediction strip at y=178 preceding keys at y=222.

Reproduce in a clean checkout at the product commit in the matching receipt. Use a pinned Exact checkout and a dedicated seeded simulator as described in ../astra-014. Set E to this evidence directory outside that checkout and OUT to a fresh absolute output path. Use the version-specific phone27.sh, phone28.sh or phone29.sh for historical fixtures.

```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$E/build30/build30.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
for theme in light dark; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/phone.sh" "$OUT/$theme" "$UDID"
done
python3 "$E/frames.py"
python3 "$E/verify.py"
```

## Run 30

Exact e28bbae03d5fe9d54a35f5497112066438ebdf83 and Wawona b751c8194c237e4d74008d68d41f9b4174087fc3. Executable SHA-256 d337af3d9cf8e62922f91850f1e1f5f78a477f52bbb73eb984557b935f6d5c57. The header editor adopts no autocorrection, no spelling and, on iOS 17 or later, no inline prediction. Ordinary fields retain their existing traits. These are per-editor preferences. The input method can still decide which UI to present.

On this simulator the active Machines screenshot no longer shows the suggestion strip. Before typing, the 724 by 44 point strip at y=178 in run 29 disappeared in run 30. The key region still began at y=222. The active field moved from y=134 to y=178. The right scroll viewport at y=78 grew from 100 to 144 points. The first attempt (attempt30.sh) exited 65 after the filter updated. The instantaneous AX width was 270.51 against a required width above 437. The second runner (phone.sh) waits up to eight seconds for the same predicate on the same installed binary and records the typed state before asserting it. No screenshot certifies a later interaction.

Open review items include the reserved 64 point bottom tab band, the alternate landscape navigation and compact rail, OS 26.5 and physical device coverage, Dynamic Type and accessibility beyond these AX checks. The rail and alternate toolbar are deferred per the owner. No app or system keyboard preference was changed globally.

Run 30b rechecked all four installed hashes without reinstalling. Both queries filtered their catalogs, the typed field was 538 points wide at y=178, Close restored the filtered-out row, and rotation preserved the bottom field and Add alignment. Then the second rotation to portrait and native Back did not expose the North row within eight seconds. Exit 65 at line 413 precedes the portrait library screenshot and Add assertion. The precise failure is returning to the catalog. A missing Add button alone cannot explain this result. No run 30 dark success is claimed. The run 28 dark pass predates the stricter assertion.
