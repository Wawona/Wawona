# Native Linux core and GTK client transport receipt

Run [51911779303](https://github.com/Wawona/Wawona/actions/runs/51911779303), immutable Wawona source 62b9039fc66b365338781b841680295c087ed77c. Rust nightly-2026-10-23, Linux x86_64, stock GTK 4.14.5, xkbcommon 1.6.0.

All workflow steps passed. Core linked and loader closure verified. Cold compile/link 174439ms; no-op 101ms with 202 fresh / 0 rebuilt / no artifact writes and no linker invocation; actual source edit 3718ms, restoration 3736ms. Linux native system XKB selected and real stock GTK client connected to Wawona Rust core.

The 828×629 screenshot is a reconstructed PNG of actual wl_shm pixels received by Wawona from gtk4-demo. It is not a screenshot of the Exact product, native presenter, authenticated remote session, hardware GPU, or proof of input/resize/decorations. Independently inspected: the screenshot shows the actual GTK Demo header, tabs, list and text. No placeholders.

Archive 17897644838, 4,310,123 bytes, SHA256 d4dba5c0d79ef61267e0ad27e41a722052c5d00c4dd37804f21921fa968cee38. Independently downloaded ZIP and verified all 25 extracted SHA256SUMS entries. Selected raw receipts and actual PNG committed here; full archive contains raw client SHM, libwawona.so, full compile and linker logs. No support promotion beyond these explicit gates.
