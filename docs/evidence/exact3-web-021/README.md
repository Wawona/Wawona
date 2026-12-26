# Verified native browser density and clean keyboard-active visual proof

[Run 51931963888](https://github.com/Wawona/Wawona/actions/runs/51931963888) · [Original actual client artifact](https://github.com/Wawona/Wawona/actions/runs/51931963888/artifacts/17906376805)

24/24 complete actual client profiles (Chromium, Firefox, WebKit desktop and emulated phone). All 228 original screenshot sizes/SHA-256 receipts independently verified. Actual read-only stage 79.03–79.87%; active pointer stage 77.31–77.56% (previous 69.41–70.38%), surpassing the stronger 72% gate. Native active title 21px; native control font14px; compact closed toolbar desktop 53–54px, phone75–77px. Release, Disconnect and Controls summary retain ≥44px touch targets, native focus and no overflow. Actual forced-color, scoped accent/override and relative CSS fallback remain verified; 48 normal theme samples minimum4.99:1.

Original keyboard-active light/dark captures were taken after actual focused wl_keyboard press/release caused amber client commit but before native Ctrl+A, all with zero selected characters. Browser Ctrl+A was then actually exercised without suppression, with no remote send: Chromium115, Firefox61, WebKit0 local selected characters. Separate native shortcut screenshots preserve actual behavior. Held-key release and keyboard leave caused purple commit, producer cleanup, exact axis and buffer acknowledgement all passed. Actual core linked build42.038s, no-op0.135s, zero Compiling lines, identical guest/client hashes.

No physical handset, actual wl_touch, IME, multitouch, GPU import or full protocol/production support claim. Previous verified scope remains bounded; user-visible UI grade separate from engineering gates.
