# ASTRA 013. Apple split navigation and search

Review candidate only. See [run 20](#run-20) for the latest code.

[Selected North before](pad27-native19/selected.png) | [Selected North after](pad27-native20/selected.png) | [iPhone North](light20/north-selected.png) | [Display](light20/scrolled.png) | [Dark](dark20/scrolled.png) | [Search](light20/reopened.png)

## Run 19

Wawona 6caee71affec5232713b92a1da746ff2ee3f9957 pins Exact fc12580ad6be80e9e0771163817dad00bdb507eb. Xcode 27.3 (27C47), simulator SDK 27.3, iPhone 17 iOS 27.2 BF682381-A6FB-4339-8481-C581BCAADE34, 874 x 402 points landscape. The universal simulator executable still declares 17.0. Run 19 establishes no iOS 15, physical device, transport or macOS result. The two open client tabs are UI fixtures. No live client claims.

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

Keep this evidence directory and sibling astra-012 outside the clean source worktree. Set E to the absolute path of this directory. Use the pinned framework, the existing staged common-cancel backend and a dedicated simulator. From the run 20 product source root run the following in bash. For run 19 substitute light19/build19.sh.

```sh
export WWN_APPLE_SMITHAY=common-cancel CARGO_BUILD_JOBS=1
export EXACT_ROOT=/absolute/path/to/pinned/exact
bash "$E/light20/build20.sh" "$OUT"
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

## iPad follow-up

The same universal build 19 was installed on iPad Pro 11-inch M5 (12 GB) iPadOS 27.2, F5F7CF0E-0847-4CA8-AA9E-AB195BB0B851. CatalogSetup created North via Add Machine. pad27-pad19 then failed waiting for Close or Cancel. pad27-clear19 failed looking for Hide keyboard after tapping Clear text. pad27-native19 verified Clear text, keyboard disappearance, both socket frames, restored Display and retained selection on return to Machines. The iPad presents persistent search in the sidebar. Use bash "$E/ipad.sh" "$OUT/tablet" "$UDID" on a fresh dedicated iPad. To use an existing North profile as in the reruns, omit the CatalogSetup selector.

The native accessibility tree reported a Machines title even when it was invisible. The title frame spanned y=143.5 to 184.5 pt. Its scroll ancestor began at 256 pt. See title-ancestors.txt. diagnostic-only.png shows the result of clearing the top-edge content scroll view with the debugger. It is excluded from acceptance. The regression check uses original XCUIScreen PNGs. For the light 2x iPad capture, title.swift checks x=32..<339 and y=287..<369 in display pixels. Before rebuilding we required at least 2000 pixels with all three sRGB components below 96, compared with zero in the broken launch and 6453 after a tab switch. This guards against clipping. It cannot judge typography.

mac19.txt records only the macOS Contract compiler result. final-macos.plan was an older ASTRA 010 output. These plans differ. No macOS binary claim follows.

## Run 20

Wawona e361a7bd72e6d2d774758700ba860fa4d1d67a33 pins Exact 1278d0a33df3a42dbea18320eef5ac9f7b8a78a2. For this source use light20/build20.sh and the same simulator installation commands. The optional installed-app argument to verify.py now checks run 20. Signatures are verified before installation. The shared host checks the top reader again after laying out split columns and relinquishes the top edge if it clips the native large title. It leaves the scroll view's own clipping enabled.

| iPad Pro light, 2x | Catalog | Selected North | Returned from Settings |
| --- | ---: | ---: | ---: |
| pad27-native19 | 0 | 0 | 6453 |
| pad27-native20 | 6377 | 6453 | 6453 |

The measurement counts dark pixels in the same native title frame. The restored heading is visible on cold launch and after selection. The blank detail prior to a first selection remains. Settings search, Clear text, keyboard dismissal and retained selection passed on the same build. See pad27-native20/tests.log and the original images. The older run 19 failures are retained for diagnosis.

Run cargo test -p exact-apple-tool --lib build::swift_hooks from Exact. 116 passed, 644 filtered. This is a filtered host suite. mac20.txt records why cargo xtask ui macos could not launch. xtask/src/exact_host.rs still calls host/apple/build.mjs, absent from this Exact revision. AppKit source was left alone.

Review navigation in the paired selected North shots. The sidebar title is present after the change. Remaining visual checks include the wide blank detail before selection, nested list inset below the scope bar, client strip affordance, accessibility type sizes and keyboard traversal. No visual score is assigned.
