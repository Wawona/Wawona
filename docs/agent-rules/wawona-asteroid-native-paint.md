# AsteroidOS Exact paint = native qml-asteroid

Exact / ExactKit on AsteroidOS must appear **1:1** with native AsteroidOS
QML apps (qml-asteroid, helloworld, stock and third-party apps). Contract
structure stays Exact; paint is AsteroidOS.

Canonical Exact prose: sibling Exact `docs/asteroid-native-paint.md`.
Skill: `wawona-asteroid-native-paint`.

## Oracle

- [asteroid-helloworld](https://github.com/AsteroidOS/asteroid-helloworld)
- [qml-asteroid](https://github.com/AsteroidOS/qml-asteroid)
- Stock: settings, stopwatch, timer, alarm, calendar, calculator, music,
  weather, compass, hrm, flashlight, diamonds
- Emulator: AsteroidOS QEMU + Wayland
- [Application list](https://wiki.asteroidos.org/index.php/Application_list)

## QML grammar (must match)

| Kit | Use |
|---|---|
| `Application` + `centerColor` / `outerColor` | FlatMesh face (per-app colours; not solid / wallpaper) |
| `FlatMesh` (via `Application`) | Diamonds-style mesh; `flatTireHeight` margin |
| `Label` + `Dims.h` / `Dims.w` | Type scale |
| `ListItem` + `iconName` (`ios-*-outline`) | Settings / list rows |
| `LayerStack` | Drill-down (settings) |
| Horizontal snap `ListView` | Peer pages (stopwatch) |
| `DeviceSpecs.hasRoundScreen` | Round / flat-tire inset (circular faces first-class; Wear `roundSafe` is sibling geometry only) |

Do **not** paint Wear Material or phone Exact CPU chrome as the product
Asteroid look. Do not ship square-only chrome into clipped round corners
(Wear OS and AsteroidOS both accommodate circular displays).

## Hard rejects

- Phone / Wear Material chrome on the Asteroid face
- Green from headless Exact CPU list shots alone
- Pixel-parity with Apple Watch or Wear OS as the Asteroid pass bar
- A custom Asteroid skin that is not qml-asteroid
- Solid / wallpaper bg instead of FlatMesh; ignore round / flat-tire

## Do

- Grade next to helloworld / stopwatch / settings on the same emulator or device
- Prefer qml-asteroid controls in the Qt shell (`exact/host/asteroid/qt/`)
- Keep Contract no-tells; leave type/colour/metrics to the platform shell
