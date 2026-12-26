# Compact browser-native live toolbar, partial checkpoint

[Run 51917977890](https://github.com/Wawona/Wawona/actions/runs/51917977890) · [Original artifact](https://github.com/Wawona/Wawona/actions/runs/51917977890/artifacts/17901271047)

18/24 complete profiles, including all six Firefox and six WebKit active profiles and six read-only profiles. All 172 screenshot hashes verified against the original hosted artifact. Actual 65% stage, native focus and 44px touch target tests pass before the Chromium selected-tab color failure. Firefox and WebKit active stage covers 69.4–70.4% of viewport (desktop and emulated phone); read-only 72.6–75.5%. Both themes pass selected tab text contrast for Firefox (5.62:1) and WebKit (5.23:1).

Original dark/light captures here show real causal magenta client pixels through the active toolbar, and the genuine amber keyboard client commit. Chromium original failure dark screenshots demonstrate white text against vivid blue. Chromium's six active profiles are incomplete: the strict 4.5:1 tab gate failed after real pointer commit. Do not infer an all-engine pass, keyboard or scroll proof on this revision. Prior revision complete proof remains at exact3-web-017. Fix the shared browser semantic role, not a per-browser color hack or weakened assertion.
