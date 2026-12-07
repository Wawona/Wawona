# Concept art + FigCraft vs live Exact (2026-11-19)

Hard professionalism bar (`rubric.json` v2). Pixel-parity is **not** the pass
criterion. Shared semantics + host-native idiom are. Valley-glass wallpaper and
frosted blur = **host paint**, not Exact Contract tells.

## Authority

| Layer | Path |
|---|---|
| Art comps (refs) | `platform-concepts/{macOS,iOS,…}.png` (`figcraft/refs/` are symlinks) |
| FigCraft editable | `figcraft/Wawona-ALL_TARGETS.figcraft` |
| FigCraft DESIGN | `figcraft/DESIGN.md` (valley-glass world) |
| Flagship export | `figcraft/exports/v4-main/{machines,concept}.png`, `v4-settings/settings.png` |
| Per-host plates | `figcraft/exports/v3/* · concept.png` |
| Live dogfood | Exact web `http://127.0.0.1:8765/` (Operate) |
| Platforms | repo `platforms.json` `ALL_TARGETS` |

## Intentional product deltas (do **not** score as misses)

From overnight concept grade + product rules:

1. **Platform Targets** sidebar: removed / ignore in concepts
2. **Sidebar Library** duplicate of titlebar segment: removed (segment only)
3. **Transfers** chrome: deferred
4. **Settings as peer root tab** (iOS concept bottom Settings tab; some plates): **forbidden**. Gear cover only
5. **Web concept** middle “live session + Logs/Events” column: product Present is separate; Machines hub stays catalog+inspector
6. Exact **no-tells**: no hex glass / wallpaper forced into Contract

## Concept world (DESIGN.md) vs live Exact

| Axis | Concept / FigCraft | Live Exact (web dogfood) | Gap |
|---|---|---|---|
| Material | Frosted glass over valley landscape | Flat black / system fills | **Host paint** miss |
| Accent | Electric blue primary CTA | System blue Start / select border | Partial |
| Status | Neon green / cyan / grey dots | Similar dots | Near |
| Brand | Bridge mark + “Wawona Compositor” strip | Segment + Search + gear | Brand strip miss |
| Machines IA | 3-col: filters · catalog · inspector | Yes at ≥900 / ≥1100 | **Strong** |
| Catalog | Dense list rows + photo thumbs | Grid kind-wells / list; demo thumbs refused | Structure OK; photo thumbs miss |
| Inspector | Hero thumb + **Open Session** / Pause / Stop strip + Overview tabs | Start + Edit fields; weaker hero | **Primary CTA / hero miss** |
| Settings | Gear cover; disclosure `Label … Value ›` | Gear cover; PrefSwitch/Select | Structure OK; control language diverge |
| Sessions | Destination / Exposé | TabOverview cards | Functional; sparse vs Machines density |

## ALL_TARGETS matrix

Status: concept plate exists · Exact UI host · live graded vs concept · verdict.

| id | Art PNG / v3 plate | FigCraft | Exact UI | Graded vs concept | Match (IA / idiom / material) | Notes |
|---|---|---|---|---|---|---|
| **macos** | `macOS.png` · v3/v4 Machines | editable near plate | available | yes (prior ~62–90 tip; soft) | **partial / strong / weak** | Flagship. 3-col IA closest. Valley-glass = AppKit vibrancy debt. Brand strip + Open Session strip still weak |
| **ios** | `iOS.png` · v3 iOS plate | plate only | available | **no** | **partial / diverge / weak** | Concept: home cards + **bottom Settings tab**. Product: gear cover, no Settings tab. Phone = push detail, not 3-col |
| **ipados** | `iPadOS.png` | plate | available | **no** | **planned** | Concept wants multi-window + wide split. Exact wide split exists; ungraded |
| **android** | `Android_Tablet.png` · v3 Android | plate | available | **no** | **partial / diverge / weak** | Material glass + rail. Live Exact android host ungraded. Expressive = Android 16+ |
| **web** | `Web_DOM.png` · v3 Web | plate | available | **yes (dogfood)** | **partial / diverge / weak** | Live 3-col + segment match macOS flagship more than Web plate (Web plate = session+logs center). Material flat. Best current evidence host |
| **windows** | `Windows.png` | plate | available | **no** | **planned** | Fluent concept. No live grade |
| **linux** | `Linux.png` | plate | available | **no** | **planned** | GTK concept. Product planned |
| **visionos** | `visionOS.png` | plate | planned | **no** | **planned** | Spatial panes; multi-window parity with macOS class |
| **tvos** | `tvOS_Apple_TV.png` | plate | planned | **no** | **diverge** | Focus hero + Home/Apps rail. Product Exact = Machines-first focus; Settings gear |
| **watchos** | `Apple_Watch.png` | plate | planned | **no** | **diverge** | Glance stacks + complication. Exact chrome role-only; ungraded |
| **wearos** | `Wear_OS.png` | plate | **blocked** | **no** | **n/a host** | No Exact Wear host |
| **asteroidos** | `AsteroidOS_Oppo_Watch.png` | plate | available | **no** | **planned** | Wearable density |
| *(extra)* | `Android_XR.png` | plate | n/a | n/a | n/a | Not in ALL_TARGETS |

## Hard professionalism scores (concept fidelity)

Not soft cheer. Gate for concept fidelity this pass: treat **90** as “IA+idiom ship”; material host paint tracked separate.

| Surface / host | Score | Cap reason |
|---|---|---|
| Web Machines vs v4-main | **68** | IA 3-col good; no glass/valley; inspector hero/Open Session weak; grid vs concept list |
| Web Settings vs v4-settings | **72** | Gear cover + General keys; Pref* ≠ disclosure rows; no frost |
| Web Sessions | **55** | No dedicated concept; sparse vs Machines |
| macOS Exact vs macOS.png (prior) | **62** | CONCEPT_GRADE.md; brand/toolbar still open |
| iOS / iPad / Android / TV / Watch / Wear / Asteroid / Windows / Linux / vision | **ungraded** | Concept plates only; no hard live grade |

**Product-feel vs flagship concept (web dogfood): ~65.** Below hard gate 95 and below soft gate 90.

## Biggest deltas to close (ordered)

1. **Inspector:** square hero + primary **Open Session** (or Start) strip + Pause/Stop like v4-main (Contract structure; paint host)
2. **Host paint:** valley wallpaper + frosted panes on macOS / iOS / Android adapters (not Contract hex)
3. **Catalog density:** list-row rhythm closer to concept when List view; photo thumbs when `sessionThumbnails` real
4. **iOS idiom:** implement phone concept stack **without** Settings bottom tab (map Settings → gear). Regrade iOS live
5. **tvOS / watchOS:** dedicated Exact layouts from plates (focus hero / glance), not desktop-shrunk web
6. **Web plate:** either update Web concept to match product IA (segment + 3-col) or accept Web plate as aspirational IDE and grade web against **macOS v4-main** (current practice)

## Evidence refs

- Concepts: `exports/v4-main/machines.png`, `v4-settings/settings.png`, `exports/v3/*`
- Prior grades: `history/artifacts/GRADE-2026-11-18.md`, `overnight/CONCEPT-GRADE-2026-11-19.md`, `macos/CONCEPT_GRADE.md`
- Status table: `ALL_TARGETS_STATUS.md` (update Graded column when hard grades land)
