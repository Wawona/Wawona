# Canonical Android startup package (runtime still open)

Run [51941777590](https://github.com/Wawona/Wawona/actions/runs/51941777590), actual package job 160593734067 success, source 8d919af43975c56938bfbb37b032353aa0fc2a92, Exact 710f60b1c9832243a1d5fce3bc41ff1498f27e54. Independently verified [artifact 17911038852](https://github.com/Wawona/Wawona/actions/runs/51941777590/artifacts/17911038852) ZIP SHA-256 f0c1baf4f742a2f72679dd16f701fd241ded2729482acb92fee49d35e0e134fd.

- Signed native x86_64 APK SHA-256 eb7e9353526c4822c32cd5db138cf7c51e49aa9b36cf6f1d1a99af5b7f97541f, APK v3 verified, zipalign 16KiB.
- Actual newly linked core SHA-256 8f4faa054d3d8d19745b8eba2891211755f486b97f7074578163378c193c8150, byte-identical APK member, x86_64 ELF 16KiB LOAD alignment, JNI idle and startup/teardown symbols.
- Actual Exact host ELF SHA-256 640f28b3f5323da6a9e178250eb88be0d47726503c5c2627371e43b167c4d57a.
- Canonical native XKB resource AAR SHA-256 c590d44c9336c99ac30d4c0c616beeb83ebbfbea1e96f341d31ea4b4c1b16446 matches previous local deterministic archive. Actual compiled resource table raw/wawona_xkb_archive, actual ExactResources entry res/raw/wawona_xkb_archive.json. Independently decoded real APK raw resource, verified pinned source hash, actual 294-file payload and SHA-256 df7397ad3636b7a6c59d9efbc2ba7c3a95714fc27444691cfe98703178cb5f38 (actual rules/evdev and license).
- No core start, socket binding, XKB extraction in app, lifecycle or actual Wayland pixels yet. Replay requires actual product foreground startup success label, actual XKB hash log, native startup/teardown result=1. No CPU advance or physical claims.
