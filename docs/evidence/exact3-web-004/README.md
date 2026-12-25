# Exact 3 Web v45 convergence: actual product and integration passed

[Run 51815556044](https://github.com/Wawona/Wawona/actions/runs/51815556044)
tested actual product source `ec534877d7b3efed5d4ebdadb125dd1d9c7c25fc`
with pinned Exact `18f20985fd8dde5e3111e5fe5e55598e6483236e` and
the separate actual merge checkout `c9601fd5efa6cee9bc7e4d62b6149d633302d06a`.

| Scope | Result |
|---|---|
| Isolated web Contract and static build | Pass: 0 errors, exit 0 |
| Actual merge Contract for Web | Pass: 0 errors, exit 0 |
| Rust/Chromium, Firefox, WebKit transport fixture jobs | All pass |
| Actual product browser launch, search ranking, empty/clear, keyboard/touch, split and Settings | All 3 browsers × 2 profiles pass |
| Real Wayland client pixels and authenticated seat | Not proved |
| Physical-device runtime, full accessibility and Exact demo catalog | Not proved |

[Manifest](manifest.json) records all 42 artifact screenshot hashes;
each hash was independently recomputed from the downloaded original
[artifact](https://github.com/Wawona/Wawona/actions/runs/51815556044/artifacts/17860164756).
These are actual product captures, not a design mock or transport fixture.

| Engine | Desktop | Touch phone |
|---|---|---|
| Chromium | [Detail](chromium-product-desktop-detail.png) | [Detail](chromium-product-phone-detail.png) |
| Firefox | [Detail](firefox-product-desktop-detail.png) | [Detail](firefox-product-phone-detail.png) |
| WebKit | [Detail](webkit-product-desktop-detail.png) | [Detail](webkit-product-phone-detail.png) |

Independent review of the actual Chromium inspector and WebKit Settings
capture confirms v45 portable chevrons and consistently styled desktop
edit, pin and tag controls are visible, and the browser-only viewer
capability wording is retained. Secondary labels remain small and low
contrast; the desktop Settings page still exposes host-only controls
while the separate viewer cannot negotiate decorations. Native web
accessibility and supported-capability gating need further product
work. This convergence pass is not a release or North Star sign-off.
