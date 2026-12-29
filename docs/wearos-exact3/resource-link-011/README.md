# Actual AGP linkage, resource evidence collection blocked

Exact source 08c5f0b3ca57f5ae90b25cccb0d1fb6f789101a9, run [51938536562](https://github.com/Wawona/Wawona/actions/runs/51938536562), actual job 160583547632 exit 1. Independently verified [artifact 17909158371](https://github.com/Wawona/Wawona/actions/runs/51938536562/artifacts/17909158371) ZIP SHA-256 fed00b1208cfa90b94e4ac4f97e311499b35e0ed32ee0a07af61f537eb2a72f7.

- Actual new strict resource-directory Rust test 1/1 (132 filtered).
- Actual strict raw SDK exporter 77/77 byte-identical admitted digests.
- Actual standard AGP processReleaseResources BUILD SUCCESSFUL in 27s, 14 tasks.
- Collection failed because AGP 9 does not use the guessed build/intermediates/processed_res path. No resource archive bound; no native product APK or UI.
- Repaired discovery uses the real Gradle task's declared outputs and identifies a single actual resource-only archive by valid ZIP manifest/table; no guessed internal path, no stripped entries. Exact candidate 2890e13cda2dd44e5665e0199d3ffc3d35bf0102.

Next scoped run must produce actual archive and ExactModules/ExactResources/release marker from the real admitted plan. Native hybrid package and matched app launch remain separate gates.
