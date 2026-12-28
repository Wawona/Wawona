# Compact search and split rotation

Use the same dedicated simulator as ../ui, with the saved North and Test profiles and two existing tab records. No session startup is required. The system appearance is light unless marked dark. Each build folder records product, framework, installed hashes, SDK, and deployment floor. Use the two exact source checkouts for that receipt and the existing common-cancel backend. Run the matching build script from a clean product source with EXACT_ROOT set and WWN_APPLE_SMITHAY=common-cancel. Supply a fresh output directory, then install its ios/Wawona.app with simctl. Compare installed hashes before using the test wrapper. replay10 is shared by subsequent Swift-only fixes. Both compiled assets were compared byte for byte after each build.

Run bash docs/evidence/astra-012/search/run.sh OUTPUT UDID from the product root. Use split.sh in the same directory for the Settings and cold landscape route. Each output directory must be new. Tests capture full-resolution images and UIKit accessibility descriptions. Checked-in AX excerpts are filtered. These tests use the public accessibility surface. They do not verify every underlying view class.

## What failed

* before shows native Search, Test input, filtering and Close, then a blank after rotation. wide9.png is the separate simulator capture after the timeout. Earlier probes found a focused field reporting false for isHittable, an invalid typing target when addressing the keyboard itself, and a fuzzy query Nor that retained both records. The test sends text to the focused field and checks the Test result. Direct field hit testing remains a separate gate.
* intermediate preserves the failing landscape state after guarding only ordinary tab updates. UIKit recreates the controller to refresh accessible identifiers and takes a different path.
* collapse preserves the first working split after that rebuild. The reverse rotation crashed. The symbolicated stack identifies TabBarHost teardown while a retired navigation bar held the item already transferred to the compact stack.

## Measurements

The source device for these scans is 874 by 402 points at 3x. Run xcrun swift measure9.swift IMAGE on a landscape-left XCUITest PNG. The scan decodes sRGB and reports runs longer than 20 pixels. before9.txt uses ../ui/owner8/light/north-selected.png. In the old sidebar, x 200 changed from eaeff2 to f2f2f7 at y 396. In collapse/selected.png the full height is eaeff2. The selected machine differs, so compare only unobstructed background. The trailing safe-area strip at x 2520 remains white. It still needs work.

The search affordance follows Apple's button appearance in https://developer.apple.com/design/human-interface-guidelines/search-fields. UIKit supplies the tab button, focused editor, keyboard, and Close. This is catalog search. It does not search Settings. The header field is retained on wide layouts. UIKit 18 introduced UISearchTab and 26 added automatic activation. The SDK fallback code has not been run on 17 or 18.

## Direct stack transfer

The light and dark runs on d35aadcc use Exact 8cc1ee23. Full commits and the installed executable digest are in light. Search9 passed in both appearances. Search opens, Test filters out North, Close restores both rows, rotation exposes the sidebar, Test opens, rotating back exposes the native detail, and Back returns to the library. The 116 Swift hook tests passed with cargo test --lib --offline --locked -j1 -p exact-apple-tool 'build::swift_hooks::' in Exact. This is a subset of the workspace.

The cold launch has an invisible Machines heading. title.swift counts pixels with absolute red-channel difference at least 64 from the background within the large-title accessibility frame. Coverage was zero cold in both appearances and 15437 pixels after cancellation or Back. cold12.png is a separate simctl launch. The accessibility heading alone is insufficient evidence.

initial-back and initial-back-dark failed an immediate accessibility hit check on Search after returning through Settings, Display, Machines, North, portrait, Back. ax-light and ax-dark failed again after six seconds using split.sh. The independent physical.sh test taps the center of the observed frames. It opened the keyboard and closed it on the light simulator, even though both controls reported false for isHittable. This does not establish VoiceOver access or physical-device behavior.

## Missing title diagnosis

title-diagnosis is a clean product run with earlier title binding. It still produced zero cold title pixels. In a separate launch of this simulator app, LLDB inspection via public UIView subviews, superview, alpha, clipsToBounds and coordinate conversion showed the system title in a scroll view starting 44 points below its lower edge. See geometry.txt. Temporarily clearing the controller's top content scroll view in that process restored the heading. This was an experiment only. No debugger-altered image is included as acceptance evidence. Earlier binding was removed. The host change leaves clipping intact and excludes inset clipped readers from top-edge title ownership on iOS 26 and later.

## Title fix evidence before the Dynamic Type change

Use current/Wawona.app.astra-receipt for the exact build pair. Wawona d08e7b91 and Exact b9b8d442, iPhone 17 simulator, iOS 27.2, Xcode 27.3, iOS Simulator SDK 27.3, deployment target 17.0. The installed hashes are in current/edge14-installed.sha256. No iOS 15 support claim. The scoped hook suite passed 116 tests. No all-demo or all-platform claim.

Run run.sh and physical.sh separately with the standard large text setting in light and dark. current/light and current/dark contain Search9. current/split-light and current/split-dark contain the Settings and coordinate tests. All four exited 0. Use split.sh for the independent accessibility predicate. The title scanner now finds 15437 pixels cold, after cancellation, and after Back in both themes. The native search button is at x 319, y 791, 62 by 62 points. The active field measures 330 by 48 points with a separate 48 by 48 Close. The sidebar search and machine rows share x 78 and width 270. Search height is 44, row height 54. Pinned has a 44 point accessibility frame. Pin and Edit now live in the navigation bar at y 28. Their 36 point visible AX frames do not prove larger hit targets.

Open issues include the trailing white safe-area band, an empty secondary area when no row is selected, floating tabs over lower content, and low-contrast custom client session buttons. Search and Close both reported false for accessibility hit testing even when coordinate taps succeeded. No VoiceOver result is inferred. This evidence covers a simulator, no device, iPad, or new macOS regression run. No private user references are included.

The d08e7b91 dark accessibility-medium run of Search9 exited 0. Set the category with xcrun simctl ui UDID content_size accessibility-medium and restore the original category after testing. This exercises a single larger text size. The fixed title sampling frame applies only at standard large. The independent current/ax run exited 65 on the Search button after Back at standard large, even after waiting for isHittable. The simulator was restored to dark and large.
