# iPhone rotation, native Back and catalog controls

Use the dedicated iPhone 17 simulator with iOS 27.2, 874 by 402 points landscape at 3x. Xcode 27.3, iPhoneSimulator 27.3 SDK. The simulator contains the same seeded North and Test records as astra-014-phone. The open-tab labels are fixture state. This test does not start a Wayland session.

## Negative control

Run 30c used the unchanged run 30 app from ../astra-014-phone/build30. The second portrait Back returned to a visible library. North was painted but absent from the accessibility tree after eight seconds. See modern-back30c/back.png, back.ax and exit 65. The additional run 30d inspection of the same installed executable used UIView ancestry and UIWindow.hitTest at (350,84) and (100,320). Both landed on SceneContent. North at (16,290,370,54) and its list ancestors had interaction disabled and accessibility descendants hidden. See probe30d.txt. The inspection did not establish the delegate identity.

## Layout audit

The supplied 2048 by 943 pixel image has a split at x=801 (39.1%). Left and right edge bands are about 133 pixels wide. Search spans x=166 to 768 near y=167 to 262. The scope control ends near y=363 and the first row starts near y=484. The white Pin and Edit faces measure approximately 111 by 74 and 123 by 74 pixels. Start measures about 165 by 87 pixels. These are image bounds, not UIKit hit regions. The native reference split widths are comparisons, not layout constants.

The current product already projects Pin and Edit through a navigation header. The earlier white text buttons are in a separate Contract path. The existing Apple button configuration implements bordered-prominent. Keep Rust scene coverage authoritative. The UIKit host must deliver Back to the same scene instead of locally enabling blocked descendants.

* [Apple toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) describes navigation placement and grouping.
* [Apple buttons](https://developer.apple.com/design/human-interface-guidelines/buttons) distinguishes prominence and target size.
* [Apple tab bars](https://developer.apple.com/design/human-interface-guidelines/tab-bars) describes top-level navigation.

## Reproduction

Use a clean checkout at the product commit recorded in the build receipt with EXACT_ROOT at its framework pin and the dedicated seeded simulator as described in ../astra-014. Set E to this evidence directory, OUT to a fresh output directory and UDID to that simulator.
```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
bash "$E/build31/build31.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
for theme in light dark; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/phone.sh" "$OUT/$theme" "$UDID"
done
python3 "$E/frames.py"
python3 "$E/verify.py"
```

## Build 31

Exact restores missing delegates when an active stack returns to a tab. The Apple catalog menu uses the existing portable filter role. At rest, the scope and filter controls end at y=122 pt. North starts at y=156 pt. The split ends at x=364 pt (41.6%). The system tab bar occupies y=338 to 402 pt. Both typed fields end at y=206 above the keyboard at y=222.

The Add test revealed a separate defect. The bar exposes a Back button named add-cancel at (20,66,36,36). A second Cancel appears at (16,128,40,40) in the body. The test reached Add and returned, but the two dismissal affordances need separate correction. This run does not verify Edit, compact rail behavior, older OS versions, Dynamic Type, or device builds.

## Editor tests

Use phone32.sh in place of phone.sh for the extended Add and Edit checks. The scripts run against the installed product. Use a fresh output path and the build script matching the installed receipt. The offline verification script checks archived runs only.

* Run 32 moved the actions to the header. Cancel appeared in the correct bar but Back remained beside it. Exit 65. Reproduce the experimental source with build32/duplicate-back.patch on f7030d2c. Its commit is local only.
* Run 33 refused conditional section headers at Contract lowering. Run 34 was stopped before testing due to a misindented Display header. Both remain local experiments.
* Run 35 enabled sheet presentation. Cancel and confirmation appear in a single navigation bar on Add and Edit. Cancelling Edit did not restore the Edit action within eight seconds. Exit 65. The router's open operation replaces the tab chain. It discarded the detail visit.

## Build 36

Check out product 513f9be724a07eaf0bb97eb6fb69db09c8be5b49 and Exact 3fe047097de66333fa9e4154c68aca92a0215f95. Use build36/build36.sh and phone32.sh for the full run. The same test runs in both appearances. The editor sheet keeps a detail visit underneath it when presented from North. Add and Edit each require one Cancel, a confirmation in the navigation bar and no underlying Back button in the exposed tree. Cancel returns to the original tappable destination. These tests do not submit a profile.

Compare the original XCUITest attachments without resizing. The machine list has no pinned group in this fixture. The existing grouped header is hidden when empty. Its 34 pt contribution disappears. The control remains 44 pt tall and the selection remains 54 pt tall. In light mode the blank span at x=819 between the control fill and selection decreases from 121 to 19 physical pixels. Samples use half-open pixel intervals and sRGB after applying the PNG orientation.

```sh
swiftc measure.swift -o "$OUT/measure"
"$OUT/measure" modern-phone-{light,dark}-{31,36}/machines-rest.png
```

Open checks include pinned sections, larger text, smaller widths, standalone keyboard and VoiceOver navigation, iPad, OS 26.5 and older systems, macOS and the remaining demos. The standard phone tabs remain visible in landscape. The alternate compact rail and landscape toolbar have not been implemented. No new transport or live client tests are included.
