# iPhone 17 Pro Max, iOS 27.2, compact catalog

Reproduce with the rotation README, same Exact pin and third/build3.sh, replacing the product checkout with the revision in Wawona.app.astra-receipt and the test script with this directory's run.sh. For the lifecycle use a dedicated catalog containing North. The installed signed executable, plan and IBC matched the candidate. The host client uses local simulator IPC. No guest login or physical device tested.

CatalogSetup, zero-swipe testColumns and testMenu passed. Descending replaced Ascending in the live UIKit menu. The light suite exited 65. Bridge was not hittable after one swipe in testSettings. Its landscape AX frame was (78,442,800,52) against a 440 pt viewport. The portrait row improved to 400 of 440 pt. Cold-launch screenshots sometimes lack visible titles even when an AX heading exists. XCUITest logged delayed animation completion. No responsiveness or visual approval is implied.

## Selected state

Run `xcrun swiftc measure.swift -o measure && ./measure selected.png` here. The tool reads this landscape-left capture's raw image and reports contiguous sRGB runs longer than 20 pixels in display coordinates. At 3x, the original is 2868 by 1320 px. The row top moved from 354.3 to 226 pt. The scope ends at 176 pt, leaving 50 pt before North. The list uses a 28 pt leading inset relative to the safe area versus 16 pt for search. At y=760 px, the white row occupies x=[270,1038). At x=2720 px a white strip runs the entire height beyond the detail background. The sidebar loses its material at y=396 px. Inspect selected.ax.txt for point geometry.

The tab bar, search and navigation bar expose native roles. RadioSegments mounts UISegmentedControl beside child accessibility buttons. ButtonMenu supplies UIMenu. The row is an unselected button, not a selected collection cell. The detail title is static text. Pin and Edit are appearance-none buttons inside scrolling content at 34.3 pt high. Start is 40.3 pt high. AX bounds do not measure UIKit hit slop. See Apple's [buttons](https://developer.apple.com/design/human-interface-guidelines/buttons), [toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) and [sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars).

## Live session

Exit 0. Both sockets unlinked. See live/pixels.log, both client JSON files and sync markers. The declared center tolerance is 2 per RGB channel. A center pixel after a configure does not establish settled rotation or prove cancellation.
