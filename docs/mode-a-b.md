# Wawona Mode A vs Mode B (product-wide)

Canonical split for **every** privileged feature: graphics Desktop, Wawona Swinging Bridge,
shell, VMs, containers, and package management. Prefer this over older prose
that treated “Mode B” as macOS-iland-only.

| | **Mode A** | **Mode B** |
|---|---|---|
| **Who** | App Store / TestFlight / Play / store-shaped macOS | TrollStore or Sileo on iOS/iPadOS, SIP fully disabled for macOS Desktop/LockScreen (`csrutil disable`), rooted/privileged Android |
| **Distribution** | Apple / Google store binaries; notarized `.#wawona-macos` | TrollStore `.tipa`, `repo.wawona.io` Sileo packages, desktop-host macOS flavor |
| **In store IPA/AAB** | Only Mode A. No Cranelift, no `MAP_JIT`, no Hypervisor. iOS 27+ Wasm may use WebKit JIT through WasmerSDK | **Never**. No Mode B engines, no jailbreak strings |

Related: [`iland-mode-a-b-desktop.md`](./iland-mode-a-b-desktop.md) (macOS iland
Desktop dylib), [`swinging-bridge.md`](./swinging-bridge.md), [`vms-containers.md`](./vms-containers.md),
[`wasm-package-manager.md`](./wasm-package-manager.md),
[`repo.wawona.io`](https://github.com/Wawona/repo.wawona.io).

Tracking: [#162](https://github.com/Wawona/Wawona/issues/162).

**Longevity rule:** [Apple OS longevity and native UI fidelity](agent-rules/wawona-apple-os-longevity.md).
Mode A has an evolving verified store-compliant range. Mode B permanently
targets iOS/iPadOS 13.0 through latest with separate per-channel install
qualification. Both modes must meet version-specific Exact UI quality gates.

---

## Mode A. App Store / Play compliance

Design every iOS-family and Play path as Mode A first.

### Always true on Mode A

- In-process ports where Apple mobile forbids `fork`/`exec` of arbitrary code
  (`wwn-zsh`, dispatch, libssh2).
- **No JIT** on Apple mobile (no `MAP_JIT`).
- **No Hypervisor.framework** in store IPA (no private hypervisor ents,
  cargo `ios-hv` off).
- **VMs / containers (iOS family):** Wawona Relay `StaticCpu`.
  Planned. Fail closed until Relay boots NixOS. Containers = OCI pull
  plus container-in-VM on that same Relay engine. Not QEMU. Not UTM.
- **Wasm packages:** `repo.wawona.io/wasm/` + Files drop + `wpm`. Bytecode as
  **data** for Wawona Runtime (`wwn-wasm`). Not Mach-O, not `.deb`.
- **iland:** `libiland_userland.a` present callback only (no Desktop `.dylib`).
- tvOS / watchOS: **no** VM/container machine kinds (policy). visionOS shares
  the iOS-family Relay VM/container profile UI and remains planned until its
  runtime bundle is ready.

### Never in Mode A binaries

- QEMU, TCTI, UTM, or `wwn-qemu-run` as a VM or container CPU.
- Sileo / Procursus APT client UI, jailbreak Desktop/LockScreen engage, “install
  Mode B IPA” prompts.
- References to `repo.wawona.io/jailbreak/` or `.deb` tweak install from the app.
- Unsigned native code download/`dlopen`.

---

## Mode B. TrollStore / jailbreak / SIP / root

Mode B is **privileged host** access. Platforms:

| Host | Mode B trigger |
|------|----------------|
| **iOS / iPadOS** | TrollStore `.tipa`, or full jailbreak packages from `repo.wawona.io` (Sileo) |
| **macOS** | Desktop/LockScreen (iland Mode B): SIP fully disabled (`csrutil disable`) + `wawona-macos-desktop-host`. Other privileged Mode B paths (Swinging Bridge) are separate. |
| **Android** | Root / privileged paths outside Play requirements |

### iOS / iPadOS Mode B channels

iPadOS products start at iPadOS 13. iOS 11 and 12 are not supported.

| iOS version | Mode A normal IPA | Mode B TrollStore `.tipa` | Mode B Sileo `.deb` |
|---:|---|---|---|
| 13 | If store, SDK and host permit and verified | Not available | Targeted, where supported and verified |
| 14-16 | If store, SDK and host permit and verified | Eligible versions only | Targeted, where supported and verified |
| 17 | If store, SDK and host permit and verified | 17.0 only | Targeted, where supported and verified |
| 18 | If store, SDK and host permit and verified | Not a permanent-signing target | Targeted, where supported and verified |
| 26 and later | If store, SDK and host permit and verified | Verify channel eligibility independently | Targeted, where supported and verified |

The intended Mode B artifact floor is 13.0 (Sileo `.deb`) and 14.0
(TrollStore `.tipa`, subject to actual eligibility). Mode A's effective floor
is independently determined per release. Qualify the deployment, signing
and runtime lanes in Cargo/xtask and CI; use an older compatible toolchain
where required. This table specifies targets and channel constraints, not
verified availability of every artifact.

TrollStore and Sileo are separate products. The TrollStore build is
`com.aspauldingcode.Wawona.ModeB`, packaged as
`Wawona-{calver}-iOS-arm64.tipa` and signed with `ldid`.

| Capability | TrollStore `.tipa` | Sileo full Mode B |
|------------|--------------------|-------------------|
| Desktop + LockScreen foundations | IOMobileFramebuffer own-display greeter | IOMFB plus jailbreak integration |
| Shell sessions | Bundled Wawona zsh virtual PTYs | Procursus/host PTYs may be added |
| Host CLI / APT | No | Yes |
| **VMs** | Relay. `IosHv` on M1/M2/A16 ≤16.3.1 when probe passes; else StaticCpu. Planned | Same Relay engine |
| **Containers** | container-in-VM on that same backend | Same Relay engine |
| Wasm JIT | Deferred. Wawona Runtime remains Mode A | Deferred |
| Wawona Swinging Bridge | No | Yes |
| Doorman / ElleKit | No | Deferred Sileo provider |

| Product gate | TrollStore `.tipa` | Sileo full Mode B |
|---|---|---|
| Minimum iOS | **14.0** | **13.0** |
| iOS 13 availability | Not installable | Jailbroken `.deb` only |

TrollStore permanent-signing support is iOS 14.0 beta 2 through 16.6.1,
16.7 RC, and 17.0. TrollStore Lite in the jailbroken vphone lab is an
installer for that lab, not an expanded public `.tipa` compatibility claim.

The TrollStore tipa launches the normal Machines and Settings UI. Desktop
Replacement is off by default. Turning it on and using Replace now (or Start
on Weston/Niri) takes the panel with `iLand` IOMFB so those compositors
can use DRM/KMS. Text consoles are `wwn-igetty` plus a Wawona PTY. Turning
the toggle off restores IOMFB and returns Machines. UIKit stays input and
lifecycle glue. There is no framebuffer machine-picker GUI. Wayland and
Metal IOSurfaces present to IOMFB without a CPU copy. `wl_shm` remains an
explicit upload fallback.

### Mode B `.deb` on `repo.wawona.io` (critical)

`repo.wawona.io` must **automatically package and publish** a **Wawona iOS Mode B
`.deb`** (Sileo-installable), distinct from the App Store IPA and the
TrollStore `.tipa`.

When a user installs that Mode B `.deb` via Sileo they get:

1. Containers with **JIT** enablement  
2. Virtual machines with **JIT** enablement  
3. Access to **jailbroken iOS APT tooling** already on device (and repo `.deb`s)

App Store / TestFlight builds remain Mode A only and **must never** embed or
switch into this jailbroken product’s JIT backends.

### macOS Mode B (summary)

- iland Desktop/LockScreen: `libwayland-mac.dylib` in `.#wawona-macos-desktop-host`
  only. See [`iland-mode-a-b-desktop.md`](./iland-mode-a-b-desktop.md).
- VMs: Virtualization.framework (already privileged vs MAS).
- Containers: Apple Containerization (macOS-only engine).

### Android Mode B (summary)

- Play = Mode A (no root required for Home/Desktop Mode A story).
- Mode B = root/privileged bridges (Wawona Swinging Bridge Mode B, optional faster VM paths).
- Never ship Mode B-only code in Play AAB.

---

## VMs + containers. Design both modes always

`wwn-vms`, `wwn-containers`, and Wawona Machines UI **must** compile and reason
about Mode A and Mode B on iOS family at all times. Feature flags / product
flavors select the engine; Mode B code is **absent** from store artifacts
(compile-time `#if`, separate scheme, or stripped link), not merely hidden.

```text
                 Machines: virtual_machine | container
                              │
              ┌───────────────┴───────────────┐
              ▼                               ▼
     Mode A (store IPA)              Mode B (TrollStore / Sileo)
     Relay StaticCpu                 Relay IosHv (window) or StaticCpu
     planned, fail closed            planned; HV only inside OS/SoC window
              │                               │
              └──────────┬────────────────────┘
                         ▼
              shared: OCI pull, profiles, waypipe/vsock GUI (iland)
```

See [`relay-ios-hypervisor.md`](./relay-ios-hypervisor.md).

| Concern | Shared | Mode A only | Mode B only |
|---------|--------|-------------|-------------|
| OCI pull / CAS | Yes | - |. |
| Machine profiles UI | Yes (no jailbreak copy in A) | Store strings | May mention JIT/Sileo on website; B IPA may expose JIT settings |
| Guest boot engine | Interface | Relay jitless | Relay Mode B CPU |
| Container run | Interface | container-in-VM (jitless) | container-in-VM (JIT) |
| Verification | - | `verify-*-mode-a` / no JIT symbols | CI for Mode B IPA + Sileo package |

Implementation plans: [`vms-mode-a-b.md`](./vms-mode-a-b.md),
[`containers-mode-a-b.md`](./containers-mode-a-b.md) (also mirrored in
`wwn-vms` / `wwn-containers`).

---

## Package manager inside Mode A + Mode B

From [`wasm-package-manager.md`](./wasm-package-manager.md):

**Wasm is not platform-native** (tradeoff vs a Mach-O port). The payoff is a
**portable Wawona Runtime** plus dedicated **`wpm`**, with **full App Store /
Play compliance** via WASI P1/P2. The Runtime itself has **no Mode B flavor**.

| Channel | Mode A | Mode B |
|---------|--------|--------|
| `repo.wawona.io/wasm/` | Default registry for `wpm` / Packages GUI | Same Wasm registry still works |
| `repo.wawona.io/jailbreak/` APT | **Forbidden** in app | Sileo + Mode B IPA; native `.deb` tweaks + host APT |
| Files.app `.wasm` | Yes | Yes |
| Debian `.deb` as Runtime packages | Never | Never (`.deb` ≠ Wasm) |

Store builds: Wasm-only package client. Mode B: Wasm client **plus** jailbreak
APT ecosystem.

---

## Documentation firewall

| Surface | Mode A detail | Mode B / jailbreak / JIT |
|---------|---------------|---------------------------|
| App Store IPA, TestFlight, Play | Full | **Zero** |
| `wawona.io` user docs | Full | Allowed on dedicated pages |
| `repo.wawona.io` | `/wasm/` | `/jailbreak/` + Mode B IPA packaging |
| Cursor / AGENTS rules | Both, labeled | Both, labeled |

---

## Hard rules (review checklist)

1. **Never ship Mode B to the App Store / Play.** Separate artifact + CI gate.
2. **Design A and B together** in `wwn-vms` / `wwn-containers` / Wawona. Shared
   OCI and Machines model; divergent engines behind a capability gate.
3. **iOS Mode A VMs/containers = Relay jitless only.** Fail closed until Relay
   boots NixOS. No QEMU / UTM.
4. **iOS Mode B VMs/containers = Relay plus Mode B CPU.** Fail closed until
   Relay boots NixOS. Slim tipa until then. Official guest disks only after
   Relay frames. Never QEMU.
5. **Wasm packages are Mode A-safe** and remain available under Mode B; they do
   not replace jailbreak APT.
6. **Do not conflate** iland Mode B (macOS dylib), Wawona Swinging Bridge Mode B, and iOS Mode B
   IPA. Related privilege class, different artifacts.
