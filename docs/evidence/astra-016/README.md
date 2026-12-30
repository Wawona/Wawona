# Two-destination phone split

The iPhone 17 simulator runs iOS 27.2 against the 27.3 simulator SDK. The profile contains North and Test with two fixture session labels. No remote runtime or live Wayland traffic is involved.

Run 37 uses product be56e724d8569b6c7163519d7e5c385085d06834 and Exact 0d6243da501fc86cbd33e28c1565198a14a1bc00. The tab controller keeps the actual stacks. A paired symbol tab list with a search-equipped primary on a compact landscape phone projects its alternate destination as a native bar action. The identifier, label, symbol and press come from the original tab. The existing projected Add action returns to the top row. The portrait interface uses the standard three tabs including Search.

Compare ../astra-015/modern-phone-light-36/machines-rest.ax with modern-phone-light-37/machines-rest.ax. The 874 by 402 point display gains the former 64 point tab strip. The 28 point field moves from (38,278,260,28) to (38,342,316,28). Add and Settings share y=28. UIKit places Hide Sidebar beyond Settings. The gear is the last authored action, short of the requested outermost position.

The light test waited twice for UIKit animation completion on the second portrait rotation. A read-only CALayer inspection during the second wait found one animated tab highlight sized 94 by 54 points. The timeouts are preserved in tests.log. No animation was removed or suppressed. Test completion is distinct from interaction latency.

Use the fixture preparation from ../astra-014 and the product and framework refs from each receipt. Set E to this evidence directory, OUT to a new path, and UDID to the dedicated seeded device. Run from the pinned clean product checkout.

```sh
export CARGO_BUILD_JOBS=1 WWN_APPLE_SMITHAY=common-cancel
bash "$E/build37/build37.sh" "$OUT"
xcrun simctl bootstatus "$UDID" -b
xcrun simctl install "$UDID" "$OUT/ios/Wawona.app"
for theme in light dark; do
  xcrun simctl ui "$UDID" appearance "$theme"
  bash "$E/phone.sh" "$OUT/$theme" "$UDID" || exit $?
done
```

Use python3 verify.py to check archived receipts and geometry. The tests pin and unpin North, exercise Pinned and All, navigate to Settings and back, type both searches, rotate twice, return via Back and cancel Add and Edit. They do not save drafts or exercise the sidebar toggle. Compact rail, older systems, iPad, macOS, assistive technology and hardware remain separate checks.
