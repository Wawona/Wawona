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

## Density and native references

Run 24 uses Wawona a2646712c6c9ca3b3cd69399d213647dc4b7b1ce and Exact 36d88b006e1ff085d71952b91c7119aa70ca8532. The universal simulator build uses SDK 27.3 with a 17.0 minimum. Run 23 is the same-state baseline. Both use the same seeded North profile on each tablet. No guest was started. The saved Guest Runtime menu value reflects a stored preference. It provides no evidence of a local container launch.

The reference run launched com.apple.Preferences and com.apple.DocumentsApp through XCUITest on each dedicated simulator. The reference folders retain the screenshot hashes and stripped frame measurements. Full Apple app screenshots and unfiltered trees remain local. The original Wawona captures accompany the AX extracts. The iPad 10th generation on 17.0 (21A328) and the iPad Pro 11-inch on 27.2 (24B8117) use 2 pixels per point. Measurements below are portrait screen y coordinates in points. The status and safe area precede the first navigation row.

| Surface | Detail title | Sidebar search | Sidebar bar ends | First detail control or cell | Full sidebar rows |
| --- | ---: | ---: | ---: | ---: | ---: |
| 17 Settings General | 39 | hidden | 126 | 91.5 | 17 |
| 17 Bridge 23 | 77.5 | 127 | 178 | 294.5 | 11 |
| 17 Bridge 24 | 39 | 75 | 126 | 119 | 11 |
| 27 Settings General | 43.5 | 86 | 140 | 121 | 17 |
| 27 Bridge 23 | 143.5 | 192 | 246 | 360.5 | 11 |
| 27 Bridge 24 | 97.5 | 140 | 194 | 185 | 11 |

The first stock cell on 27 is a General information card. Its title AX frame can exist even when its visual title is in the card. Bridge measures the actual picker, 10 points inside its row. The catalog only contains 11 settings. All fit in both builds. The row height remained 52 points despite changing inner padding. Stock regular rows measured 44 on 17 and 52 on 27. Files on both systems starts the Recents cell directly beneath its sidebar toolbar. The new split title shares the existing navigation row. The 27 tab controller still consumes an extra 54 points above it. The 17 selected rows reported Selected in AX but lacked visible fill in run 24.

Reproduce from the same clean source and seeded simulator as run 22. Keep E on the evidence revision and use a fresh OUT. Run stock.sh only on a dedicated test simulator without personal content. Run geometry.py on the archived evidence for both orientations, including Machines and Files. AX frames can include invisible content. The row count tests frame containment and does not substitute for pixel inspection.

```sh
bash "$E/build24/build24.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
xcrun simctl ui "$UDID" appearance light
bash "$E/stock.sh" "$OUT/stock" "$UDID"
bash "$E/portrait.sh" "$OUT/portrait" "$UDID"
for theme in dark light; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/fields.sh" "$OUT/$theme" "$UDID" wide
done
python3 "$E/geometry.py"
```

Both stock runs and the four portrait runs exited 0. Run 23 covered both wide appearances on both iPads. Run 24 covered both wide appearances on 17. The 27 portrait case exited 0 before the remaining queue was held with status 75 for memory pressure. Only executed cases are included.

## Run 25. Selection on sibling navigation stacks

Wawona f2bb6263795bc8ca6075ec957a5caa43b0bfb64d uses Exact 5ec65cd4c9999754d12bff6674c6d62a3508624a. The framework previously mounted sidebar presentation only when the inspector API owned both columns. Earlier systems had two sibling navigation controllers. They carried AX selection but showed no visual feedback. Both now share the same selected-row configuration and remove it when the pair separates. The shared margin sample sent to Rust restores the missing inner margin from the opposing UIKit minimum only when one is zero on a legacy split.

On 17 portrait the North and Bridge AX rows now occupy x=20 through 292 within the 312 point column. They previously ran to 312. The detail label moved from x=328 to x=348, placing it 16 points inside the 20 point group inset. The search field and list share both horizontal edges. The title stayed at y=39. The selected Bridge background changed from white on white to dedee3 on f2f2f7 in sRGB. This is a neutral selected fill, distinct from stock 17 Settings blue. No custom blue overlay was added.

Run python3 selection.py pad17-portrait24 pad27-portrait24 pad17-portrait25 to sample 288 pixels per strip. The adjacent sample for North in run 24 is the group exterior, so the white card alone did not prove selection. The Bridge neighbor is an unselected row.

The first combined runner sidebar.sh passed Portrait014, then failed Sidebar013 at the assertion that tapping Clear must dismiss the keyboard. The overall exit was 65. pad17-search25 and pad17-portrait25 retain the same underlying run. The earlier system presents separate Clear and Cancel controls. legacy.sh uses the existing older system test with explicit checks for both. It asserts that Clear restores the catalog and keeps editing, types the query again, checks Cancel containment, dismisses the keyboard, verifies label and field alignment, selects Display and returns to North. It runs on a dedicated device with the saved North profile.

The two legacy.sh runs on 17 and 18 exited 0. The 18 pixel comparison still found white on white. A read-only inspection of the running 18 simulator application with legacy.lldb showed the selection view at the full 272 by 54 points and a white resolved background. Both UIKit sidebar configurations returned systemBackground. See legacy18.txt. The navigation controller exposed the Settings navigation bar identifier without its visible title after Cancel. AX selection and a navigation bar identifier alone do not prove either visual state.

## Run 26. Legacy grouped surface

Wawona 786bc403b832e7699b74f8370918827d71b2e926 with Exact 40af7c9b98c3f4e094eb06a53801d8583d14f4fd. The simulator app SHA-256 is 0952bec53998b6a3d32fefeb8bcdd83924032e24df66acb12acc4905d9371228. Use build26/build26.sh in the procedure above and run bash "$E/legacy.sh" "$OUT/legacy" "$UDID" with the seeded profile. Both installations matched the linked app. Both XCUITest runs exited 0. selection.txt shows 288 pixels per region. The 18 selected fill is ffffff against f2f2f7 on both screens. The 17 fill remains dedee3 against f2f2f7. Run verify.py to check the receipts, interaction logs and row alignment. The number 26 identifies a build, not a runtime.

The 18 navigation bar still reserves space without drawing the Settings sidebar title. Skipping the large-title scroll adjustment alone did not restore it. The 18 Machines title returns. The top tab band on 18 and 27, selection appearance compared with stock, Dynamic Type, further theme coverage and newer system regression on this binary remain open. No physical device or AppKit acceptance follows from the simulator results.
