# carol/tvos-visionos-wayland evidence

## Proven (this tip)

| Platform | Result | Artifact |
|----------|--------|----------|
| tvOS Simulator 27.2 | **Real client pixels.** Tip compositor accepts SCM_RIGHTS pool fd, mmaps SHM, Metal-presents magenta+white-X buffer from in-process `wl_shm` demo client. Status: `present gen=1 320x240`. Unit test `demo_client_presents_magenta_not_checker` passes. | `tvos-tip-present.png` / `tvos-tip-shm-client.png` |
| visionOS tip staticlib | Cross-compile for `aarch64-apple-visionos-sim` succeeds. App links. | build logs |
| visionOS runtime present | **Still blocked.** Fresh `Apple-Vision-Pro-4K` device (`9CD91AF4…`), erase+boot, DeviceHub open, 3 launch retries: SurfBoard crash (`FBSOpenApplicationServiceErrorDomain` 5). Screenshot remains black. | `visionos-tip-present.png` |

Reproduce:

```bash
export DEVELOPER_DIR=/Applications/Xcode-27.2.app/Contents/Developer
cargo test --manifest-path Tests/tvos-visionos-wayland/tip-compositor/Cargo.toml \
  --lib demo_client_presents_magenta
./Tests/tvos-visionos-wayland/scripts/prove.sh tvos
./Tests/tvos-visionos-wayland/scripts/prove.sh visionos
```

## Deferred / blocked

| Item | Why |
|------|-----|
| visionOS live present | SurfBoard exits on every device tried (stock Vision Pro + fresh 4K). Not a tip compile gap. |
| Product `nix build .#wawona-tvos-app-sim` / `.#wawona-visionos-app-sim` | **No `nix` on this cloud Mac.** Attrs exist in `flake.nix` / `dependencies/wawona/{tvos,visionos}.nix` (wrappers over `ios.nix`). Product Smithay `WWNCore*` path not exercised here. |
| Schema `Target::Tvos` admission | Locked. See `SCHEMA-CHANGE.md`. |
| Shared Contract / `apple/src` product host wiring | Avoided per freeze. Tip stays under `Tests/tvos-visionos-wayland/**` + platform Input bridges. |
| External weston-simple-shm / PR #296 Python client on tvOS sim | Tip socket accepts SCM_RIGHTS; in-process demo proves pixels. Host-side external client spawn on tvOS App Store sandbox not required for this gate. |

## SHM path (implemented)

- `tip-compositor/src/ancillary.rs`: Darwin-safe `recvmsg`/`sendmsg` SCM_RIGHTS (FD_CLOEXEC via `fcntl`)
- `tip-compositor/src/demo_client.rs`: in-process Wayland client, tempfile pool fd, magenta+X buffer
- Host calls `wwn_tip_start_demo_client` instead of checker injection when the socket is up

## Parallel locks (unchanged)

Do not edit eifel/gerard/astra/agy/ben watch-wear branches; Exact schema/local, watch trials, wear docs, windows host; Wawona windows-host / wear workflows.
