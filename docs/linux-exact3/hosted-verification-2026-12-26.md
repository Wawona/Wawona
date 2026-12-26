# Linux Exact 3 hosted verification, 2026-12-26

Read independently from full runner logs. These are bounded gates, not a product release.

## Canonical Rust core

Run [51907004518](https://github.com/Wawona/Wawona/actions/runs/51907004518), commit e0d6446b4de589f0f8ecc277f3d205837ba8391d.

| Operation | Compiler/link ms | Rebuilt | Fresh | Artifact writes |
|---|---:|---:|---:|---:|
| Cold | 217688 | 202 | 0 | 2 |
| No-op | 143 | 0 | 202 | 0 |
| Source changed | 4774 | 1 | 201 | 1 |
| Restored | 4627 | 1 | 201 | 1 |

Actual no-op compiler freshness, unchanged artifact copy and no linker calls passed. Actual x86-64 shared ELF, required exported symbols and loader resolution passed. Client transport failed at server initialization: XKB database missing or malformed. No pixels, client input or device proof. Native distro xkeyboard-config had been installed but was not selected by the Mac-oriented root resolver.

Runner-reported artifact 17896815852, 4,219,641 bytes, ZIP SHA256 222521838b034a6780b0812bd2ab48ae68197add0fc75702d59df7de12d7a3a4. Artifact digest is from runner log, not a claimed independent download.

## GTK provider and SDK

Run [51907411536](https://github.com/Wawona/Wawona/actions/runs/51907411536), Exact d6f789f95b2ee44066a6a39921adf02077b30b47, Contract 1d60412135635341837a82720fd02f6baad29656. Stock button presenter, accessibility description, root settings (5), provider staging (2), incremental real compiler/link and ELF library fixtures (2) passed. Incremental fixture cold 131ms, no-op 7ms, changed 61ms, repeat 7ms. Native GTK search geometry in light theme measured identical to stock at requested widths 180, 320 and 240: actual widths 212, 320, 240; entry height 34 throughout, no overflow. Existing assertion wrongly expects exactly 180 despite stock minimum. The run stopped on that assertion, so no dark search pass or updated button comparison. The candidate now checks stock intrinsic minimum and identical negotiated width instead of artificially clipping GTK.

Source SDK actual CLI SHA256 0782ab05f19b2d13ff80e720d536e6a943601dba80cf7357b6c48a91a09d4d3f, 50 materialized symlinks, 221 locked packages, lock SHA256 0f183268c99c850b75a70d40e15ddb765d9ca642f9dd2c5f65ce9faaeb1b604a, source tree SHA256 7efc8b9e69a4d66fdc343c9ca41525455b11f77f748422f6341026342ae33073. Unchanged SDK reused successfully. Actual product admission original exit1, diagnostic portable role and Linux manifest copy exit0. No actual package.

Runner-reported artifact 17897215031, 35,661 bytes, ZIP SHA256 559b529a66a4adb8f502c22d73afb607e58f72fe603b372e06666dd32afbcd3a.

## Product package

Run [51908129324](https://github.com/Wawona/Wawona/actions/runs/51908129324), head 64bef42144fbc59c91548f7cdfb18f13cda035aa. Terminal pinned immutable raw source HTTP 503 before core compilation; no provider link or launch. Retry only identical immutable URL with same previously verified SHA256; no ABI substitution. Runner-reported artifact 17896747735, 1,793 bytes, ZIP SHA256 eacc0d9cf989a53bdca5087cdf86054bf55d512e99eb016f122e8a8047f5dda6.

No product pin or North Star status is promoted. Real XKB, native search and retained source SDK remain separate verification gates.
