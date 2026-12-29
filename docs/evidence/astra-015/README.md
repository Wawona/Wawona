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
