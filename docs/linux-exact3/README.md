# Native Linux Exact 3.x checkpoint

This draft is stacked on Wawona PR #257 (40d6ff42), with Exact PR #3 pinned to e91f42e28c9d1310a0c3e822ac1736535c52e073. It does not alter the Windows or macOS presenters. Historical local checks used the earlier Exact integration base 63187187 plus the same Linux patch; the newer base includes independently developed macOS/Android changes, so rerun checks before integration.

## Verified and pending

| Gate | Result |
| --- | --- |
| GTK host compilation (`cargo check --locked -p exact-linux --features providers,script --lib`) | Passed on historical combined patch |
| Native GTK host suite | 77 pass, 0 fail, 45 display tests ignored |
| Local module-schema suite | 61 pass, 0 fail, 1 ignored |
| Actual `exact check linux apps/wawona-exact3/app.contract --json` | Still rejected: unsupported Linux property `NavigationPresentation` |
| Mixed provider SDK link | Not verified: generate/pin script-Provider.lock |
| Actual Wawona launch, machine session/native Wayland renderer | Not verified |
| Actual Wawona Machines/Settings/Add/Edit screenshots and interaction | Not verified |

The ordered admission failures are retained in `admission-checks.json`. Four successive blockers were resolved on the historical checkpoint. These are not a product build pass. The Exact PR contains the real native GTK search widget screenshot CI fixture; the fixture is not a product screenshot. Local AF_UNIX socket creation was denied, so no display evidence was generated here.

Next: implement genuine Linux navigation presentation and split semantics, build/link the checked worker plus native module SDK, and replace the Linux module placeholder with a real typed session adapter to Wawona's existing GTK/libadwaita renderer. Preserve real rootless Wayland client surfaces, input and resize, independent session lifecycle, CSD/SSD, and cross-platform behavior. Verify actual interactive application in light/dark and narrow/wide, with no fake frame or session states. No Nix.
