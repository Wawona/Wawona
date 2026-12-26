# Partial real browser keyboard proof and actual hosted cache gate

[Hosted run 51906716059](https://github.com/Wawona/Wawona/actions/runs/51906716059) · [Original evidence](https://github.com/Wawona/Wawona/actions/runs/51906716059/artifacts/17897060656)

Actual c996049e5593191665b8ef75787b598fe70bfdb3, Exact 75bdb420d9406ffa33b0328dfd855e8c7a7094ab. All four non-real jobs green; actual job failed Firefox upstream scroll gate. **20/24 profiles passed**: six authenticated read-only, six left-pointer, four scroll and four separately authenticated focused keyboard (Chromium/WebKit desktop and emulated phone). Firefox scroll failed; Firefox keyboard was not run beyond upstream scroll/connection failures. It is not a keyboard-specific failure or pass.

The four passed keyboard clients really received focused wl_keyboard press AND release and committed amber; then a real held key press, remote key release and keyboard leave triggered purple. Browser shortcut, separate token, focus and post-release negative gates passed in those profiles. All 138 original actual screenshot hashes were independently checked against the artifact; eight original keyboard captures and four controlled client logs are committed here. No global keyboard, IME, physical handset, GPU, multi-window, complete seat or platform support claim.

The hosted core identity and ABI gate passed on a clean target. Actual linked build 115.971s and exact no-op 0.111s, no Compiling lines and identical guest/client binary hashes. Same-mtime changed-source negative reproduced stale source-a; local-package clean rebuilt correct source-b. ABI, content identity, exact hashes, Unix ACK smoke and cache reuse logs included. The cache save step succeeded; no claim about a future compatible-prefix hit or cross-job cold speedup until separately measured.

Next Gecko correction preserves exact ordered actual axis proof, using independently normalized native browser event receipt and fresh browser process rather than changing expected values after the client result.
