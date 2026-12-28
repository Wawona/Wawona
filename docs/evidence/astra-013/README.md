# ASTRA 013. Apple split navigation and search

Review candidate only. Wawona 6caee71affec5232713b92a1da746ff2ee3f9957 pins Exact fc12580ad6be80e9e0771163817dad00bdb507eb. Xcode 27.3 (27C47), simulator SDK 27.3, iPhone 17 iOS 27.2 BF682381-A6FB-4339-8481-C581BCAADE34, 874 x 402 points landscape. The universal simulator executable still declares 17.0. This run establishes no iOS 15, physical device, transport or macOS result. The two open client tabs are UI fixtures. No live client claims.

## Layout audit

In the supplied 2048 x 943 preview the sidebar fill ends at y=283. The controls below start at x=133 on a different surface. The first row starts around y=484, about 121 px below the scope control. North, Pin and Edit occupy content space and the Remote pill competes with the connection summary. Start sits alone below the card. Those are image estimates. Do not scale them into fixed UIKit sizes.

The current selected state uses an actual navigation bar with Pin and Edit actions, and native selection on a 54 pt machine row. Focus and Stop for an open tab have 44 pt frames. This is a different session state from stopped North. See light19/north-selected.ax.txt. The sidebar contains a scoped search field. On compact iPhone the separate Search tab focuses input. Search and Close are existing UIKit controls in different branches of the view hierarchy. See the two ancestor traces. Exact forwards accessibility hit testing to that chrome. No test coordinate taps.

[Apple search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields), [tab bars](https://developer.apple.com/design/human-interface-guidelines/tab-bars), [toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) and [sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) inform the separation of navigation, scoped filtering and contextual actions. Exact's Apple backend mounts UIKit controls. The changes are in shared Swift host templates and the semantic Contract. There is no raster imitation of system chrome.

## Read the results

* Run 16 failed. The expanded Close button lives beside the tab bar. A tab-only hit test missed it.
* Run 17 passed the original test but left a second bottom inset. Run 18 failed a tighter viewport assertion. The sidebar test also assumed a Cancel label. UIKit supplied Close.
* Run 19 uses strict.swift. Light and dark scroll frames end at y=338 pt. After swiping, Multiple Clients ends at 290 and Dependencies at 320.67. Test ends at 304.67 in light. On initial load Test extends below the viewport and needs scrolling. Content can be visible behind translucent chrome before scrolling. The assertion concerns final reachable position.
* In ../astra-012/final/split-light/scan.txt the outer detail column x=2520 was white. At the same x, Display, scrolled Display and selected North now measure f2f2f7 light or 000000 dark for all 1206 pixels in sRGB.
* modern-sidebar19 filters Settings with Bri, selects Bridge, dismisses search, selects Display and returns to Machines. Control Socket and the field both start at 303.3 pt and are 22 pt tall. Review the selected row position after clearing the filter. It can scroll out of view.
* Open visual work includes the empty detail on cold launch, the client strip contrast and remaining grouped list gap. Dynamic Type, keyboard navigation, VoiceOver and other Exact demos need independent coverage.

## Reproduce

Keep this evidence directory and sibling astra-012 outside the clean source worktree. Set E to the absolute path of this directory. Use the pinned framework, the existing staged common-cancel backend and a dedicated simulator. From the product source root run the following in bash.

```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
export EXACT_ROOT=/absolute/path/to/pinned/exact
bash "$E/light19/build19.sh" "$OUT"
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
app=$(xcrun simctl get_app_container "$UDID" com.aspauldingcode.wawona.exact app)
(cd "$OUT/ios" && shasum -a 256 -c "$OUT/ios/artifacts.sha256") # see below
```

Use the artifact list from the build output root for the archive and link map. For an exact copy of this installation use python3 "$E/verify.py" "$app". Omit the app argument to verify retained hashes, receipt, exits and, on macOS, regenerate the pixel scans. Rebuilds may differ in signing bytes.

Use a dedicated library containing North and Test with their client tabs open for strict.sh. Sidebar requires North. Each output directory must be new.

```sh
xcrun simctl ui "$UDID" appearance light
bash "$E/strict.sh" "$OUT/light" "$UDID"
bash "$E/sidebar.sh" "$OUT/sidebar" "$UDID"
xcrun simctl ui "$UDID" appearance dark
bash "$E/strict.sh" "$OUT/dark" "$UDID"
```
