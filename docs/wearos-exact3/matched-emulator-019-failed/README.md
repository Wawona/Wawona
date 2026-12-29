# Native emulator pairing: runtime gate not established

Hosted [run 51985867641](https://github.com/Wawona/Wawona/actions/runs/51985867641), job 160732672842, artifact 17926334028. ZIP SHA256 268b7c6b7ca88244ad32ee2f9df6dff5d1cddb2114299c4a604b6befdb63df97. All 28 reported original PNG/XML receipts independently matched the ZIP bytes. Input APK and Contract pins, signatures and x86_64 machine checks passed. Actual Google signed API36 Wear images booted with authenticated ADB and KVM on large round (454×454), small round (384×384), rectangular (402×476) and square (360×360).

Large round official stock ComposeStarter actually visible and resumed, Show list touch and Back passed. Exact's activity start returned Status ok but foreground returned to previous stock package: no Exact screen or interaction established. Small round, rectangular and square both app launches returned Status ok but foreground was Wear system UI with watch face; initial setup hierarchy was unready. No claim that a system screenshot is app output. All four matched gates failed. Actual signed Exact package receipt unchanged.

Next bounded diagnostic: only large round, same authenticated emulator/APKs and foreground observer; ordinary wake key, crash buffer, scoped runtime logs, process exit info and activity state before teardown. No APK rebuild or system permission/onboarding bypass.
