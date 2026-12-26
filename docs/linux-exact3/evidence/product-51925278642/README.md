# Actual product package attempt 51925278642

[Hosted run](https://github.com/Wawona/Wawona/actions/runs/51925278642), Wawona 8a322349b0cbd29f80573464ba7050499ac61314, Exact e4424f728372d1dbe1b3348bbc0d356fa39eab45, shared product Contract 1d60412135635341837a82720fd02f6baad29656.

- Immutable Terminal sparse Git checkout passed its exact commit and both canonical byte SHA-256s. Canonical native Rust core compile/link 169433ms, 202 compiler artifacts, two copied; actual libwawona.so SHA-256 7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c (same bytes as prior product core). Export and loader verification passed.
- Actual pinned Exact CLI and locked host prefetch passed; offline SDK produced the same CLI SHA-256 77ddbdac1c685be74eb660e4293aa8aa2f934bf0dbc869b7007301b65a69ddaf, lock SHA-256 0f183268c99c850b75a70d40e15ddb765d9ca642f9dd2c5f65ce9faaeb1b604a, staged tree SHA-256 7d8c758e658d5bf73a5d655e5328c4b2d7b446eebf7cc18a67953c5ce2bfa659, 221 locked packages, 50 links as successful GTK run.
- Actual diagnostic copy of pinned product Contract admitted, 0 errors, 5 warnings, 2660ms. This preserves the documented Linux manifest and semantic role adjustments in the diagnostic copy; original shared source unchanged.
- First portable package attempt refused before provider compiler because the new leased cache had no direct receipt and the recovery branch incorrectly called Cargo clean before Cargo created CACHEDIR.TAG. No package, launch or presentation proof.

Correction Exact 6e84d18fed3fd8ee606a33ed5ea94c8275e330cd uses the same production recovery helper in real leased-cache tests: absent profile may start cold; existing profile missing receipt must run Cargo clean and reject an invalid cache tag. Tests explicitly exercise first build, no-op, changed source, missing-receipt rebuild, cached repeat, external input refusal, and protection of an existing invalid-cache sentinel. Product-only orchestration 1f443695286237932eb60494674978782a638638 pins this source and runs these tests before packaging.

Artifact 17903542962, 40868 bytes, ZIP SHA-256 6fe3baeff88740bd68d6a02f560799dbb767583f487a4991692780c99455dce1. Independently downloaded and verified all 19 extracted SHA256SUMS entries. Prior native core/client and GTK UI component receipts remain distinct. No release or Atlas promotion.
