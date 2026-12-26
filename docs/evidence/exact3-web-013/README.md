# Actual native browser disclosure and compact live viewer

[Hosted run 51904122505](https://github.com/Wawona/Wawona/actions/runs/51904122505) · [Actual client UI evidence](https://github.com/Wawona/Wawona/actions/runs/51904122505/artifacts/17895532173)

Immutable Wawona ccf812817f8fafa3d86132afd0cf4dbc17b7cc3a; Exact 75bdb420d9406ffa33b0328dfd855e8c7a7094ab. All five scoped jobs passed. Actual Chromium, Firefox and WebKit each ran desktop and touch-phone emulation in read-only and pointer-opt-in mode (12 total). All 60 original actual screenshot SHA256s were independently verified. Twelve original live-state captures are committed here. Native details/summary keyboard opening and closing, hidden cleared session/control fields, actual frame preservation and minimum viewport-fit checks passed. Read-only stage used 70.5–73.6% viewport, active pointer stage 55.7–58.1%. In the matched 430×780 Chromium pointer capture, the prior stage began around y468 (40% screen height); now around y326 (58.2%), +18.2 percentage points. The new neutral background makes white client pixels distinct from letterbox.

## Independent visual grade: 75/100

- Native browser controls: 19/20. Real disclosure, stock inputs/buttons, keyboard focus.
- Hierarchy: 16/25. Clear state but still a prominent plain control panel; duplicate availability text.
- Responsive fit: 17/20. Verified six browser/viewport profiles in both modes; phone header and controls still consume more than necessary; full zoom matrix absent.
- Accessibility/contrast: 13/20. Native focus and credential hiding, clear letterbox; no screen-reader interaction with remote raster, no full contrast or enlarged-text audit.
- Polish: 10/15. Improved spacing and stage, but native browser product still feels technical rather than premium; further dark/zoom/compact toolbar proof needed.

Scope is viewer UI only. No claim for physical phones, full keyboard or scroll, multi-window or GPU, a full North Star pass, or completed platform design. Later scroll run separately found a Firefox native zoom/delta regression; do not infer scroll support from this pointer checkpoint. No merge.
