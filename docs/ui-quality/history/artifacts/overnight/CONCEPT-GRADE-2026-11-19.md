# Concept vs live web grade (2026-11-19)

Refs:
- Machines concept: `docs/ui-quality/platform-concepts/figcraft/exports/v4-main/{machines,concept}.png`
- Settings concept: `docs/ui-quality/platform-concepts/figcraft/exports/v4-settings/settings.png`
- Live: `docs/ui-quality/history/artifacts/overnight/{54,50,55,65,62}-*.png`
- Rubric: `docs/ui-quality/rubric.json` (release gate 90)

Intentional product deltas (not scored as misses):
- **Platform Targets** removed (user: ignore from concepts)
- **Sidebar Library** removed (titlebar segment only; concept still shows both)
- **Transfers** idle chrome removed

Score = weighted rubric feel for that surface. Unrun = n/a.

## 1. Machines (main)

| Criterion | Concept | Live | Score /15 or /10 |
|---|---|---|---|
| native_fidelity | Glass over valley wallpaper, traffic lights, frosted panes | Flat black Exact web chrome; no wallpaper | 7/15 |
| visual_hierarchy | Hero thumb + Open Session strip dominate inspector | Small glyph hero; single Start + … | 9/15 |
| navigation | Segment + sidebar Library + Favorites/Tags | Segment + Favorites/Tags only (Library deduped) | 9/10 |
| layout | 3-col ~268 / catalog / ~372; dense rows ~58 | 3-col present; rows card-like; inspector thinner feel | 7/10 |
| functional | Running VM selected; Open Session / Pause / Stop | Start/Stop works; Open Session strip missing | 11/15 |
| accessibility | Labels + status | Labels + status dots OK | 8/10 |
| adaptive | Desktop-wide | OK at 1512 | 8/10 |
| state | Running green / Ready cyan / Stopped gray | Similar neon dots; some Ready/Stopped mix on Native Shell | 3/5 |
| consistency | Glass cards + pills | Exact grouped lists; less glass | 3/5 |
| polish | Glow select, soft blur | Blue border select; flat | 2/5 |

**Machines total ~67 / 100.** Layout IA match strong. Design material + inspector hero/CTA weak vs concept.

Gaps (design, not IA):
1. No valley wallpaper / frosted glass
2. Inspector: square ~88 hero + horizontal **Open Session / Pause / Stop**
3. Row thumbs richer; Running uptime caption
4. Storage meter `6.4 / 20 GB` when VM has disk (live “Profile only” correct for Native Shell)
5. Catalog header denser (Sort Name chip OK; concept is quieter)

## 2. Settings cover (General)

| Criterion | Concept | Live | Score |
|---|---|---|---|
| native_fidelity | macOS Settings disclosure rows (value + ›) | PrefSwitch / PrefSelect (checkbox + popup) | 8/15 |
| visual_hierarchy | Title + caption; blue selected nav row | Title; General selected; Extra **More** group | 10/15 |
| navigation | General…Permissions only | + Env Vars / About / Dependencies | 8/10 |
| layout | Modal split; inset groups | Same split; glass less; Done blue | 8/10 |
| functional | Appearance / Sessions prefs | Same keys wired | 13/15 |
| accessibility | Row labels | OK | 8/10 |
| adaptive | Modal ~560 | Matches | 8/10 |
| state | On/Off as text | Checkboxes | 3/5 |
| consistency | Chevrons throughout | Mix select/switch | 3/5 |
| polish | Frosted over Machines | Opaque dark sheet | 2/5 |

**Settings total ~71 / 100.** Structure close. Control chrome ≠ concept (disclosure vs switch).

Gaps:
1. Nav selection: concept bright blue pill; live quieter
2. Row pattern: concept `Label …… Value ›`; live native control widgets
3. Concept has no More/About/Deps in primary rail (live More is OK product; not in v4-settings PNG)

## 3. Sessions

No dedicated concept PNG. Grade vs Machines chrome + destination role.

| Criterion | Notes | Score |
|---|---|---|
| native_fidelity | Titlebar segment OK; bare page | 6/15 |
| visual_hierarchy | Title + “1 open” + search + one card | 7/15 |
| navigation | Segment only; Close All present | 8/10 |
| layout | Huge empty black; search wider than card | 4/10 |
| functional | Term session + close | 10/15 |
| polish | Sparse; card icon generic | 2/5 |

**Sessions ~52 / 100.** Usable. Not design-complete vs Machines density.

## 4. Images

No concept PNG. Live: Catalog list, both Ready on macos.

| Criterion | Notes | Score |
|---|---|---|
| native_fidelity | Inset-grouped list OK | 7/15 |
| visual_hierarchy | Title + caption + Catalog | 8/15 |
| navigation | Segment only | 8/10 |
| layout | Center column; empty lower half | 5/10 |
| functional | Status correct | 12/15 |
| polish | Minimal; no thumbs | 2/5 |

**Images ~58 / 100.** Correct. Thin.

## 5. Runtimes

No concept PNG. Live: This host list; Wasm green Available; VM/Container Available.

| Criterion | Notes | Score |
|---|---|---|
| native_fidelity | Grouped list | 7/15 |
| visual_hierarchy | Clear | 8/15 |
| navigation | Segment | 8/10 |
| layout | Same empty void | 5/10 |
| functional | Host gates correct | 13/15 |
| polish | Status color inconsist (Wasm green vs white) | 2/5 |

**Runtimes ~60 / 100.** Correct. Thin.

## Rollup

| Surface | Score | Verdict |
|---|---|---|
| Machines | ~67 | IA pass; material/inspector miss concept |
| Settings | ~71 | Structure pass; control language miss |
| Sessions | ~52 | Functional; empty / weak hierarchy |
| Images | ~58 | Functional; sparse |
| Runtimes | ~60 | Functional; sparse |
| **Weighted product feel** | **~64** | Below release gate 90 |

## Priority fixes toward concept (design)

1. **Machines inspector:** square hero + Open Session / Pause / Stop strip
2. **Atmosphere:** wallpaper or at least frosted grouped surfaces (web-safe)
3. **Settings rows:** disclosure-style value+chevron where concept shows them (or accept Exact Pref* as platform-native and update concept)
4. **Destinations:** fill lower void (empty state illustration, recent, or pin content top with secondary panels)
5. Unify Available status color on Runtimes
