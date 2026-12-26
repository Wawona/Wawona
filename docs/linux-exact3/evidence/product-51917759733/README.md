# Product build checkpoint 51917759733

[Hosted run](https://github.com/Wawona/Wawona/actions/runs/51917759733), source 3f7c3526f429b523268e46c10840042c4d28811f, Exact e4424f728372d1dbe1b3348bbc0d356fa39eab45, Contract 1d60412135635341837a82720fd02f6baad29656.

- Canonical `cargo xtask backend linux --profile dev` passed: 160888ms, 202 actual compiler artifacts, 2 copied. Actual linked libwawona.so SHA-256 `7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c`. Exported isolated session ABI and dynamic loader check passed. Stock GTK 4.14.5, libadwaita 1.5.0, xkbcommon 1.6.0.
- Exact CLI `cargo build --locked -p exact-cli --bin exact` passed in 5m56s with actual pinned WASM target.
- Source SDK stage refused before generated-product admission because offline `cargo metadata` needed locked `cairo-rs v0.21.5` that CLI alone had not downloaded. No compiled-provider, product package, launch, or UI proof. Correction is isolated online root-lock fetch `cargo fetch --locked --target x86_64-unknown-linux-gnu`, followed by the unchanged offline SDK staging and lock identity verification. No source or role substitution change.

Artifact 17901215595, 33558 bytes, SHA-256 `c387061867a83b12e96c61f68813472d961e43bb45ee9e06709c1a9c7f23d83f`; independently downloaded and all 11 extracted SHA256SUMS entries verified. Previous actual core/frame and GTK reference receipts remain separate and unchanged. No release or Atlas promotion.
