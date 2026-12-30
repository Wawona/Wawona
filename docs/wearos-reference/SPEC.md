# Stock Wear OS list appearance, mapped to Exact

Source: `docs/wearos-reference/` (plain Compose for Wear OS, Wear Material 3
1.6.0 / wear compose foundation 1.6.0, BOM 2026.03.01, the same pins as the Exact
stock SDK) and the 1.6.0 sources of those artifacts. The CI `reference` job
measures it on `wearos_large_round` (454 px) and `wearos_square` (360 px) and uploads
`eifel-wear-stock-reference`. Numbers below come from the source code. The pixel
numbers in that artifact are what we compare against; this file doesn't have them yet.

## Stock structure (reference MainActivity)

```
AppScaffold                       TimeText curved along the top edge on round
└ ScreenScaffold(scrollState = TLC state, edgeButton = EdgeButton(Medium) "Add machine")
  └ TransformingLazyColumn(contentPadding = scaffold padding)
     ├ ListHeader "Machines"            first list item, centred, scrolls away
     ├ ButtonGroup [search] [settings]  FilledTonalIconButton, weight 1 each
     └ Button × 4                       icon, 1-line label, 1-line secondary label
```
Every item gets `transformedHeight(this, spec)` plus `SurfaceTransformation(spec)`,
where `spec = rememberTransformationSpec()`.

## Dimensions (1.6.0 source)

| Item | Stock value | Source |
|---|---|---|
| Root | full window; on round the list runs to the circle edge | ScreenScaffold / AppScaffold |
| List horizontal padding | 5.2 % of screen width (227 dp → 12 dp) | PaddingDefaults.horizontalContentPadding |
| List vertical padding | 10 % of screen height (227 dp → 23 dp) | PaddingDefaults.verticalContentPadding |
| First/last item minimum vertical padding | screenHeightFraction(0.23) through `minimumVerticalContentPadding` | ButtonDefaults / ButtonGroupDefaults.minimumVerticalListContentPadding |
| ListHeader | min height 48 dp; padding top 16, bottom 12, horizontal 14 dp; centred text | ListHeaderTokens, ListHeader.kt |
| Button | height 52 dp; content padding 14 dp horizontal and 6 dp vertical; icon 26 dp; CornerLarge shape; fills the list width | FilledButtonTokens, ButtonDefaults |
| EdgeButton | ExtraSmall 46, Small 56, Medium 70, Large 96 dp tall; icons 24–36 dp; hugs the bottom curve | EdgeButtonDefaults |
| EdgeButton ↔ list | the list's bottom padding becomes the edge button height plus 16 dp spacing (min spacing = EdgeButtonVerticalPadding) | ScreenScaffold.kt |
| EdgeButton visibility | "takes the available space below a scrolling list": with an overflowing list it is below the last item and rises from the bottom edge as the list reaches its end. Measured below: absent initially, at the bottom edge at the end of the list | ScreenScaffold.kt, reference run |

## Edge scaling curve

`rememberTransformationSpec()` interpolates between `smallScreen` (192 dp) and `largeScreen`
(240 dp) by screen height. A 227 dp round sits between them.

| | small (192 dp) | large (240 dp) |
|---|---|---|
| min / max element height fraction | 0.20 / 0.60 | 0.15 / 0.45 |
| transition area fraction | 0.35 – 0.55 | 0.40 – 0.60 |
| minimum scale | 0.70 | 0.60 |
| container / content alpha at the edge | 0.5 / 0.5 | 0.5 / 0.5 |
| easing | CubicBezier(0.3, 0, 0.7, 1) | same |

- Applied as a container graphicsLayer: `scaleX = scaleY = s`, `translationY = -h(1-s)/2`, plus alpha.
- The layout height is `ceil(s·h)` (transformedHeight), so following items close up and leave no gap.
- Under reduce motion the spec is a no-op, so nothing scales.
- Evaluated for 68 px rows in a 454 px viewport (ExactWearRowTransformTest), by row top:
  -34 → 0.676, 0 → 0.765, 40 → 0.882, 100…280 → 1.000, 346 → 0.882, 386 → 0.765, 420 → 0.676.
- On square screens the stock list uses the same spec. Exact deliberately doesn't apply it on
  square (Alex 8:44 PM: square stays full width). The reference measurements will show whether
  stock square scales.

## Measured stock reference (run 52683956162, artifact 18213741983)

Measured from that run's dumps and screenshots with this commit's `wear_reference_measure.py`
(both measurements pass). Density 2.0 on both shapes. Round is 454 px (227 dp), square is 360 px (180 dp).

| | round 454 | square 360 |
|---|---|---|
| Root | [0,0,454,454] | [0,0,360,360] |
| Title (ListHeader) | [156,78,298,113]: centre x 0.50, top 17.2 % | [103,69,257,107]: centre x 0.50, top 19.2 % |
| Search / Settings (ButtonGroup) | [48,145,223,249] / [231,145,406,249]: 87.5×52 dp each, 31.9–54.9 % down | [39,140,176,244] / [184,140,321,244]: 68.5×52 dp |
| Rows on the first screen | 2 fully visible. Middle row 406 px painted at y 0.68; bottom row 310 px at y 0.90 | 1 fully visible, 306 px at y 0.84 |
| After one 40 % swipe | moved 175 px. Widths 406 / 406 / 384 / 242 px at y 0.30 / 0.54 / 0.78 / 0.95 | moved 135 px. 320 / 318 / 220 px at y 0.47 / 0.78 / 0.97 |
| EdgeButton | not in the first dump. At the end of the list: [0,308,454,448], 227×70 dp, bottom 98.7 % | at the end: [0,214,360,354], 180×70 dp |

- **Square scales too.** Stock edge scaling runs on square as well: 220 px against 320 px at the bottom edge. Exact deliberately leaves square unscaled, per Alex 8:44 PM. Matching stock on square means changing that choice.
- **Bounds shrink.** The accessibility bounds shrink with the transformation in stock: desktop-linux is [68,369,386,450] at the bottom edge. Painted width and bounds width agree.
- **Rows close up.** Stock rows close up under a shrunk row, with an 8 px gap between rows.

## Mapping to Exact

| # | Stock behaviour | Exact must | Status |
|---|---|---|---|
| 1 | Full-screen root on round | Drop the diameter/√2 shape inset; keep only system/cutout insets | **Done**, Exact a361f1e8 |
| 2 | Edge scale and alpha by position, on round and square | Renderer applies the TransformationSpec from Exact-owned row frames on both shapes. The reference scales square too (220 px at y 0.97 against 320 px mid-screen, run 52683956162); square scaling follows Alex's direction to match native Wear feel | **Done** in the stock renderer (Wawona). Alpha comes from the spec, as in stock. Square scaling is new in the 2509f668 pass and unproven until its run |
| 2b | Layout uses the transformed height | Rust layout has to consume `ceil(s·h)` per row (host → Rust measured height) | **Not done.** Shrunk rows leave gaps |
| 2c | Reduce motion → no scaling | Renderer must use the no-op spec when reduce motion is on | Inherited only if `rememberExactWearRowTransform` honours it. Unverified |
| 3 | 5.2 % / 10 % list padding, plus 23 % first/last minimum | Wear OS Machines and Settings lists use `padding="10% calc(5.2% - 4px)"` (16px above the add button), so the side inset is 5.2 % in total with the 4 px card inset; middle rows paint 406 px round and about 320 px square like the reference | **Contract** 2509f668 (a06283f5 left rows 422 px, overrunning the circle). The workflow asserts middle rows within 4 px of 406/320. Percentages resolve against width, equal to height on these screens; the 23 % first/last minimum is not modelled |
| 4b | Two-line 52 dp Buttons | Machine rows show the subtitle as a second line (the stock Button's secondaryLabel); every Wear OS list row (actions, machines, Settings) is at least 52 dp | **Contract** 2509f668; a two-line Button keeps one line each, ellipsized, as stock's (run 52731506265's square wrapped the name to two lines and lost the subtitle) |
| 4c | 4 dp between list rows | On Wear OS the machines and Settings rows sit in a column with `gap=4 padding=0` (a grouped section's own gap belongs to the platform; without padding=0 the column took a cell's inset). The heading keeps 52 dp and the list's top padding is `calc(10% - 6px)` so the title text sits at stock's 78 / 69 px. The workflow asserts 6–10 px between consecutive fully visible rows on both shapes (the reference: 8 px) | **Contract** 838a5b51 + 56c45f5a. Run 52716642161 measured the 8 px gap and black page, but lost the heading (squeezed to 40 px) and narrowed rows to 342 px; 56c45f5a fixes both, unproven |
| 4 | ListHeader title as the first list item, centred, scrolling with the list | `text "Machines" role="heading"` is the first child of the Machines list section; the host projects headings to ListHeader | **Contract** a06283f5 (pinned via 19f03d33), Plan built in the workflow |
| 5 | Search/settings under the title, inside the list, as one ButtonGroup row of icon buttons | Search and Settings share one Contract `row` of icon-only buttons under the heading, as stock's two-button group, standing in 6 % of the list (12 dp) so the buttons are stock's 175 / 137 px (7eae186d). The Wear-only machines menu (scope, filters, the options→Settings flow) is a full row after the machines; the verifier scrolls to it. The renderer paints a Command with symbols, no visible text and a slot under 60% of the list width as a stock FilledTonalIconButton | **Contract** 56c45f5a (two buttons; b1d014d7 had three), renderer `isIconButton`. Unproven until its run |
| 6 | Add as the stock EdgeButton at the list's end | Add Machine (Wear's only Add) closes the Machines list as a full-width icon-only Command, 70 dp high; the renderer paints such a Command (symbols, no visible text, ≥ 80 % of the list's width, ≥ 60 dp) as a stock `EdgeButton(buttonSize = Medium)`, untransformed. The verifier scrolls to the end, captures it and requires a native Button ≥ 60 % wide, ≥ 55 dp high, in the bottom 15 % and painted (`wear_chrome_check.py edge`; the reference passes, the Canvas footer fails) | **Contract** 7eae186d, renderer `isEdgeButton`. Not done: stock keeps the EdgeButton on screen and shrinks it as the list scrolls away (ScreenScaffold); ours scrolls in with the list end. No + to X morph (the Contract has no state for it). Unproven until its run |
| 7 | TimeText along the top curve | The native renderer overlays stock `TimeText()` along the top edge (curved on round, straight on square) on every native list screen (Machines, Settings), above the rows, taking no touches. The verifier requires light text pixels in the top 11 % across the middle 30 % (`wear_chrome_check.py timetext`; the reference passes, run 52723059915 fails) | **Renderer**. Non-list screens (detail, Display) have none. Unproven until its run |
| 8 | Rotary scrolls the list | `rotaryWearOffset` | Exists |
| 9 | Non-list screens (detail, display, settings header) are inset by stock ScreenScaffold padding | Per-element safe insets (Alex 9:05 PM). The watch title band (Settings, menu and detail headers with their back arrows) uses `10% 20% 0px` on Wear OS: 10 % down a circle the chord leaves 20 % clear each side | **Contract** a06283f5 (pinned via 19f03d33). A host-reported round region (`-exact-safe-area-corners-inset-*`) would be exact per element and also right on square; Android doesn't report regions yet |
| 11 | Dark surface, pure black page | Wear OS has no light theme; Exact paints its dark palette on every watch (the emulator leaves the night bit off). The page roles (surface, surface-container-low behind grouped lists) are black, as stock Wear Material 3 paints every screen; button and card containers still follow the dynamic scheme | **Exact** ef6a6021 (dark) and 7c21ef11 (black page). Run 52701014674 measured #24262B against stock #000000 before 7c21ef11 |
| 12 | Same theme in the reference | The reference uses the renderer's scheme, `dynamicColorScheme(context) ?: MaterialTheme.colorScheme`, and default Wear typography, so the comparison is fair | **Done** (reference app) |
| 13 | Roboto Flex typography | Native rows already use Wear M3 typography. Exact-painted text (the title band, non-list screens) uses Exact's own font scale | **Not done.** Needs the shared painter to map Wear OS text styles to the Wear M3 type scale and system font |
| 14 | Wear M3 icons | The reference uses Material Symbols; Exact paints its own symbol set (`symbol:*` vectors) | **Not done.** Needs Material Symbols vectors in the Exact symbol table for Wear OS. Not faked |
| 10 | Machine detail thumbnail | Needs a real frame source (a session snapshot from the bridge); stock has no equivalent | Not done. Must not be faked |
