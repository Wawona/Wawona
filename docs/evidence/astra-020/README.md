# ASTRA-020. Column ownership and inline titles

Use a dedicated iPhone 17 with the North and Test fixtures described in ../astra-019/README.md. These are open-tab fixtures, not a new Wayland session. For each N use the product and framework SHAs in buildN/Wawona.app.astra-receipt. Run from the product tree, with EXACT_ROOT pointing to the matching framework and its apps/wawona linked to apps/wawona-exact3. E names this directory, OUT a fresh path and UDID the simulator.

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
bash "$E/native.sh" "$OUT/light" "$UDID"
swiftc "$E/pixels.swift" -o "$OUT/pixels"
"$OUT/pixels" "$OUT/light/full.png" "$OUT/light/two.png"
```

## Run 47

iOS 27.2 at 3x, simulator SDK 27.3, minos 17.0. Compared to 46, expanded Add moved from x=740 to x=258 pt, before the toggle at x=314. The controller now retains the projected button in the primary column. Focus and Stop use capsule configuration. Edit machine profile uses the adjust symbol. The native Done item returns from Settings but draws a checkmark. Compact Add starts at x=44, inside the 62 pt leading inset. The empty rail remains white at pixel (90,780) while the expanded material is (235,238,244) in sRGB. The blue runs in pixels-light.log locate the fill only, not a color accuracy test.

Existing grouped machine rows report Button. The selected background in SidebarList.swift is a UIView with UIKit-derived properties. Stock Settings on this phone reports Cell with 52 pt ordinary rows in portrait. This is not evidence of a UICollectionViewListCell in the product.

Native020 light exited 0 in 103.780 seconds. After Back the navigation bar measured 54 pt, Add at x=346, and the root tab bar remained. No animation timeout in this log. The two 60 s waits in run 44 occurred at portrait rotation and the following Back, with no timeout changes here.
