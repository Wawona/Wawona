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

## Run 48

Use clearance.sh instead of native.sh for this build, once per appearance with separate output directories. The simulator and fixtures are unchanged. The two action frames in compact mode start at x=82 and 138 pt. Safe leading inset is 62 pt. The primary width changed from 156 to 194 pt to fit both controls. Focus moves from x=384 to 214 pt. The Settings return item now draws Done at x=766.7 with width 65.3 pt instead of the 36 pt system checkmark. The compact material is systemChromeMaterial on a sibling navigation stack, not the system split's material. Its light sample is (249,249,249). This difference remains visible.

### Route comparison

An old plan rejected with kernel schema digest differs, exit 101. Rebuilt the compiler and recompiled both sides with the pinned framework. For the before source use git archive cf43ad0543339f481caea46a6ea68a204a132f2d apps/wawona-exact3. For the after source use build48's product. From Exact build the contract binary with cargo build --locked --offline -j1 -p contract --bin contract. Run shared.sh OUT absolute/path/to/app.contract for each tree. The per-target exits are in before-48.log and after-48.log. The unimplemented local presenter targets still reject. From the product run route-check.sh NEW_DIR BEFORE/ios/app.plan AFTER/ios/app.plan. Both halves of routes48.log match. The engine probes check route presentation only and do not launch other platforms.

### Rotation investigation

After rotation at 99.72 s, clearance light waited until 159.80 s for an animation notification. rotation-wait.png is a simctl screenshot from this interval. A two-second sample of the verified simulator app PID (10 ms period) found 136/150 main thread samples waiting in mach_msg. For the subsequent Back wait only, attached LLDB to the same app and inspected public CALayer animation keys with animations.lldb, then detached. This can influence the second duration. The layer snapshot contains three match-move and twelve match-property animations with infinite duration, including the UIKit tab bar platter. A snapshot does not establish the cause of XCTest's missed notification. No animation removal or timeout change. The names in animations.txt are diagnostic output, not APIs used in the product.

Clearance020 light exited 0 in 225.320 s including both missed notifications. Treat the stalls as unresolved.
