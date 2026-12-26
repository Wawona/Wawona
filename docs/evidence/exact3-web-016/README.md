# Actual Firefox scroll and keyboard: causal proof; release gate incomplete

[Run 51909582824](https://github.com/Wawona/Wawona/actions/runs/51909582824) · [Original artifact](https://github.com/Wawona/Wawona/actions/runs/51909582824/artifacts/17898105278)

20/24 complete profiles. Unlike the previous run, both Firefox device profiles received exact vertical=80 and horizontal=40 wl_pointer callbacks and committed cyan in both scroll and keyboard modes. Both Firefox keyboard clients also committed amber on a focused press/release and purple on held-key release/leave. The four profiles failed only afterward, attempting real pointer release following native Ctrl-wheel browser zoom. The original failure captures and client logs are preserved alongside causal frames. All original screenshot hashes were independently verified against the archived artifact. This is partial proof, not a full Firefox input/cleanup claim.

Local Firefox using the captured DOM reproduced the same failure independently: CSS hit-testing identified Release at its visible center, but Playwright locator.click reported another element after native Ctrl-wheel changed innerWidth (1100 to 1228; 390 to 436). The configured Playwright viewport coordinates and CSS viewport coordinates diverged. Mapping the CSS hit point back to the configured automation viewport yielded trusted native click events on the Release button in both device profiles. This local DOM replay diagnoses test tooling only, not product runtime.

The follow-up retains real native zoom, DOM hit testing, real pointer action, trusted click target verification, explicit release, post-release client callback invariance, and lifecycle cleanup. No force click, synthetic click or weakened axis assertion. Full runtime confirmation is pending.
