# ASTRA 014. Settings accents and adaptive selection

## Run 22

Wawona b57b8d6256f74b11f5e24cc6ba326868d80b1eef with Exact 0ba47de3134276db04cb8f7cbd953a2221a040b3. Xcode 27.3 27C47, simulator SDK 27.3. iPhone 17 on iOS 27.2, BF682381-A6FB-4339-8481-C581BCAADE34. Compare run 21 from ../astra-013/light21, the negative control modern-before14, and the four modern-accent runs. The signed installation hashes and linked product receipt are in build22.

The AppKit v45 Display receipt in ../exact3-017 uses blue on tracks. The v54 closeout in ../exact3-025 shows Machines. The shared Contract already declared blue in wide Display. The adaptive route omitted the accent. This inherited UIKit green. Restoring the missing declaration corrected the tracks while preserving the other local roles.

| Enabled switch | Light sRGB | Dark sRGB |
| --- | --- | --- |
| Display | 0088ff | 0091ff |
| Input | cb30e0 | db34f2 |
| Graphics | ff383c | ff4245 |
| Bridge | ff8d28 | ff9230 |
| Display on return | 0088ff | 0091ff |

Run python3 verify.py from this directory on macOS. It uses the original PNG, AX frame in points and simulator scale to find the most frequent saturated color on a visible on-track, requiring at least 120 pixels and exact equality with the regression values. These are observed values frozen after measurement. The baseline control must be 30d158. Repeated images resolve through .ref files. ledger.tsv has one row per unique retained image. One menu screenshot is retained alongside the other runs' hashes and AX states.

About has a picker, no switch. During the dark landscape run a read-only LLDB inspection of public UIKit properties in the dedicated simulator showed SceneSelect tint db34f2, neutral white configuration foreground and UITabBar tint 0091ff. See about-native.txt and tint.lldb. The inspection delayed that run. No forced picker foreground or global accent was added. The test opens the menu and taps the already selected Info option. The neutral menu text and selection checkmark remain native. This does not prove VoiceOver or contrast across every accessibility setting.

From a clean product worktree at the indicated commit set EXACT_ROOT to the pinned checkout and use the shared common-cancel prerequisites in ../astra-013. Use absolute paths for E (this evidence directory) and OUT (a new path). Use a dedicated seeded simulator.

```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$E/build22/build22.sh" "$OUT"
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
for layout in wide compact; do
  for theme in dark light; do
    xcrun simctl ui "$UDID" appearance "$theme"
    bash "$E/accent.sh" "$OUT/$layout-$theme" "$UDID" "$layout"
  done
done
```

## Run 23

Product 66dbb9735714e7fe6a28f7ee31a4cfbf694a2094 retains the run 22 Exact pin. Install build23/build23.sh output on the same dedicated iPhone with saved North and Test session records. Run bash "$E/split.sh" "$OUT/split" "$UDID". The test begins in portrait, rotates and checks exactly one selected row, visible inspector actions and absence of the old client strip. It selects Test, goes back in portrait, rotates from Settings, verifies the selected section and corresponding pane, and checks Test is restored. It taps Focus for North then Test and uses the library action to return each time.

The inspector was selected without a launch action. Both focus snapshots identify the expected presentation container and compositor surface, and the close button was hittable. These are seeded session records. They do not establish client connectivity or a live frame, and the test does not terminate the records. The compact session strip is deliberately preserved. The split sidebar alone drops the redundant strip. Settings and Machines remain native root tabs.

The follow-up modern-accent-wide-dark-23 run timed out terminating the previous process before relaunch. See the retained exit 65. Its result is excluded. No repeated menu screenshot is required by fields.sh. See ledger.tsv for retained states. Verify the tree with shasum -a 256 -c SHA256SUMS in this directory.
