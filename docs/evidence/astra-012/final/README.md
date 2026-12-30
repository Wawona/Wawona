# Apple product UI verification

The source pair and signed executable are recorded in Wawona.app.astra-receipt. Build from c672fd465f31502401f056df22fc0c70ef2c205b with EXACT_ROOT at b9b8d4429feef32a8b82a5f224b0e90a87e7cd16. Use the staged common-cancel dependency profile, CARGO_BUILD_JOBS=1 and WWN_APPLE_SMITHAY=common-cancel. Run bash build15.sh NEW_OUTPUT with the script path resolved from the evidence checkout. It invokes cargo xtask build ios and validates the linked archive, product entry points, resources and pin. Run bash apps/wawona-exact3/tests/engine.sh NEW_REPLAY_DIRECTORY. Compare hello.plan to ios.plan and app.ibc to app.ibc. Install the app on a dedicated iPhone 17 simulator (iOS 27.2) with xcrun simctl install UDID NEW_OUTPUT/ios/Wawona.app. Compare installed files with the just-built ones. The original installed hashes are in stack15-installed.sha256.

For UI verification use the evidence checkout and the same two saved remote profiles and client tabs described in ../ui. Set the simulator with xcrun simctl ui UDID appearance light or dark. Use xcrun simctl ui UDID content_size large for the standard runs and accessibility-medium for the larger text run. Record and restore the initial values. From the product repository root run the following with independent fresh output directories.

* bash docs/evidence/astra-012/search/run.sh OUTPUT UDID exercises search, results, Close, both rotations, selection and Back.
* bash docs/evidence/astra-012/search/physical.sh OUTPUT UDID exercises cold landscape, Settings, Display, Machines, North, rotation and Back, then coordinate taps on Search and Close. These are simulator taps.
* bash docs/evidence/astra-012/search/split.sh OUTPUT UDID checks the Search accessibility hit predicate independently. See ../search/current/ax for the last strict failure on d08e7b91.

## What changed

The Contract supplies the search route, contextual commands, selected machine, filters and responsive layout. Exact's Rust engine supplies tab roles and accessibility text size. Its UIKit adapter owns the real tab controller, search tab, search controller, navigation item and split containment. The old Pin and Edit chrome was hand-styled content. The new toolbar owns these commands. The session strip still uses authored buttons and the grouped rows use native background configuration on buttons. Neither is a stock collection-view sidebar.

Compare ../search/current/accessibility-medium/detail.png to accessibility-medium/detail.png on the same simulator with Test selected in dark mode. Focus and Stop previously broke onto two lines in 97 and 81 point frames. They now stack at 362 by 68 points. Pointer Emulation went from 54.2 by 170 to 330 by 34 points. Method and its value now stack. The system tab bar still overlaps lower content, and the session strip can truncate in landscape. Larger categories and VoiceOver remain open.

Compare ../search/title-diagnosis/portrait.png with light/portrait.png. Use xcrun swift ../search/title.swift IMAGE for standard portrait title coverage and xcrun swift ../search/measure9.swift IMAGE for landscape scan lines, from this directory. The simulator screenshot has orientation metadata. Coordinates in the scan are in the displayed landscape orientation. The 62 point right margin in the grouped detail is still white in light mode. No matched claim is made between the original Pro Max image and this smaller device.

Reference points include the stock Files and Settings captures under ../ui/reference and Apple's guidance at https://developer.apple.com/design/human-interface-guidelines/search-fields and https://developer.apple.com/design/human-interface-guidelines/toolbars. No private reference images, third-party designs, or simulated product images are included. This checkpoint is for independent review.

All five recorded runs exited 0. The light and dark runs returned 15437 pixels of title coverage after cold launch, Close and Back. Both coordinate runs reported false for Search and Close isHittable while opening and dismissing the keyboard. That accessibility gate remains open. The simulator ended at its original settings of dark and large.
