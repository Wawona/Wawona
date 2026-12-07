---
name: wawona-asteroid-native-paint
description: >-
  Asteroid ExactKit paint must match native qml-asteroid / helloworld / stock
  AsteroidOS QML apps 1:1. Open when editing Exact asteroid host, wearable
  Contract for Asteroid, or grading Asteroid UI. Headless CPU smoke ≠ product look.
---

# AsteroidOS native Exact paint

## Law

Exact on AsteroidOS = **qml-asteroid** look. Same as helloworld, settings,
stopwatch, and other stock/community QML apps. Contract = structure;
`Application` (FlatMesh + `centerColor`/`outerColor`) / `ListItem` /
`Dims` / `LayerStack` = paint. Round + flat-tire via `DeviceSpecs`
(circular faces first-class on Asteroid **and** Wear; Wear uses
`isScreenRound` / `roundSafe` as sibling geometry only).

## Read first

1. Exact `docs/asteroid-native-paint.md` (QML grammar table)
2. Exact `host/asteroid/qt/README.md` + `qml/main.qml`
3. Rule `wawona-asteroid-native-paint`
4. Oracles: [helloworld](https://github.com/AsteroidOS/asteroid-helloworld),
   [settings](https://github.com/AsteroidOS/asteroid-settings),
   [stopwatch](https://github.com/AsteroidOS/asteroid-stopwatch),
   [qml-asteroid](https://github.com/AsteroidOS/qml-asteroid)

## Grade

| Path | Verdict |
|---|---|
| Headless `agent.mjs asteroid` / CPU PNG | Semantics smoke only |
| Qt shell + qml-asteroid next to helloworld on QEMU/device | Product visual |
| Wear Material / phone list as Asteroid face | Fail |

## Hard rejects

- Done claim from white list screenshots alone
- Pixel-parity with watchOS or Wear as Asteroid bar
- Third design system beside qml-asteroid
- Contract colour/font/radius tells fighting `Application` + `Dims`
- Solid / wallpaper bg; ignore round / flat-tire

## Related

- `wawona-exact-contract`, `docs/wearable-contract.md`, Wawona#246
