# Native compositors (Weston and Niri)

## No bundled clients or compositors (owner directive, 2026-12-07)

Wawona bundles **no** Wayland clients and **no** compositors. No weston,
weston clients, niri, foot, fuzzel, kmscube, cubes, or demos in any product
artifact, and no C compositor code in the Wawona tree. This overrides any
move-set, transition, in-app archive, or unlink text below.

Wayland clients and nested compositors (weston, niri, sway, labwc, ...) run
on a guest (Apple Container, UTM, Colima, remote host) and attach over the
bridge. Remote support stays: nested-compositor cursor hide, profile label
detection, recipe commands that run on the guest, Appium Colima guests.

Keep-set in the app: compositor (Smithay), Wawona Terminal (zsh, uutils,
fastfetch), Relay wasm.

Cursor rule: `wawona-native-compositors`. Packaging split: `wawona-optional-software`.

Weston and Niri stay real ports with real entry points. They ship as **debs**
(and wasm when a real module exists), not as mandatory App Store in-app
static archives. Compatibility stubs remain forbidden. Deb recipes must not
carry App Store no-fork or in-process patches.

Nested cursor hide and compositor backend rules still apply when a nested
weston/niri process is running against Wawona.
