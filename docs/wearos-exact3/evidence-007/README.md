# Wear OS native foreground app proof

The actual signed emulator image was API 36 x86_64 (`google/sdk_gwear_x86_64/emu64xa:16/BP2A.250605.006.E4/13659021:user/release-keys`). Official stock Compose starter and Exact Hello both booted and displayed their own expected UI on four SDK shapes. Capture receipts, screenshots, foreground and post-capture hierarchies are retained unchanged. Independent ZIP and 24 app capture hash verification passed. Normal initial system onboarding completed before all captures; no authentication or system activity override.

The stock Material 3 Expressive reference presents TimeText, a centered headline and curved EdgeButton on black. Exact Hello is intentionally a single text node; the white default background and edge-aligned text do not establish native wearable visual parity. Round viewport padding appears, rectangular and square default text begins at the top-left. This is not an equivalent app pair or evidence of premium Wear UI. A matched same-function Contract and stock comparison, full demo inventory, rotary, accessibility, power, lifecycle, and actual device checks remain open. Stock Show list action did not run because the label child is nonclickable (its enabled clickable ancestor can be targeted in a future scoped test). Exact Hello has no interactive control. No real Wayland client or Wawona wearable product is claimed.

- [Hosted run](https://github.com/Wawona/Wawona/actions/runs/51921247314)
- [Original artifact](https://github.com/Wawona/Wawona/actions/runs/51921247314/artifacts/17901792179)
- [Manifest](manifest.json)
