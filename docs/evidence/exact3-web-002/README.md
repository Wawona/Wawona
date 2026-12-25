# Exact 3 Web product: isolated runtime checkpoint

[Hosted run 51812879898](https://github.com/Wawona/Wawona/actions/runs/51812879898)
and its [product artifact](https://github.com/Wawona/Wawona/actions/runs/51812879898/artifacts/17858828146)
captured the actual built product, not a handcrafted page or a reference
image. The immutable branch, Exact compiler and merge SHA are in
[manifest](manifest.json). All 42 capture hashes were validated against their
original bytes; eight representative original captures are retained here.

| Gate | Result |
|---|---|
| Isolated Exact 3 Web Contract admission | Pass, 0 errors |
| Isolated static publication | Pass, exit 0 |
| Actual browser transport fixture (3 engines) | Pass |
| Actual product Chromium 151, 1100x760 and 390x844 touch | Pass |
| Actual product Firefox 153, same profiles | Pass |
| Actual product WebKit 26.5, same profiles | Pass |
| Actual synthetic GitHub merge into v44 | Fail, six nonportable SF symbol errors |
| Genuine Wayland client pixels, authenticated Wayland seat | Not proved |
| Physical device, complete accessibility audit, full demo catalog | Not proved |

The browser regression exercised native DOM searchbox typing, fuzzy ranking,
unique filter and empty state, restoration of rows, desktop split geometry,
keyboard and touch machine selection, actual presentation module mounting,
and direct Settings route plus Display entry. Each profile produced seven
screenshots and no JavaScript page errors. This proves the scoped interaction
checks only; native browser engine emulation is not a physical phone.

## Representative original screenshots

| Engine | Desktop actual UI | Touch phone actual UI |
|---|---|---|
| Chromium | [Machines](chromium-product-desktop-initial.png) | [Machines](chromium-product-phone-initial.png) |
| Firefox | [Machines](firefox-product-desktop-initial.png) | [Machines](firefox-product-phone-initial.png) |
| WebKit | [Machines](webkit-product-desktop-initial.png) | [Machines](webkit-product-phone-initial.png) |

Chromium actual embedded viewer: [desktop](chromium-product-desktop-presentation.png)
and [phone](chromium-product-phone-presentation.png). Disconnected viewer proves
mounting only; it does not prove that a Wayland client was connected.

## Independent visual review of Chromium captures

Working split, logical mobile navigation, legible machine rows and native
browser input controls. Not premium or full accessibility acceptance:
desktop secondary labels lack contrast and are small, mixed control styles
and excessive unused inspector width, search lacks a magnifier, and the
desktop inspector includes Mac-specific copy and misleading window mode for
the Web platform. These are open follow-up issues, not proof of parity.
