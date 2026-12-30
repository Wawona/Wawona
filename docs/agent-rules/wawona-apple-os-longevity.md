# Apple OS longevity and native UI fidelity (North Star)

**Permanent product rule.** Wawona maintains iOS/iPadOS 13.0 through the latest
release as the Mode B compatibility target, while Mode A retains the lowest
deployable, verified store-compliant OS range. An SDK or simulator retirement is
not permission to silently abandon an older OS, raise Mode B's target floor,
or substitute a modern-looking UI for its stock native design.

The [Apple OS history, native design and graphics map](../apple-native-design-baselines.md)
records the dated UI/graphics/API baselines from iOS 6 through the latest
release, including iPads before iPadOS, and the separate future Mode B legacy
milestone. Qualify iOS/iPadOS 13 through latest first. Only then pursue iOS 6
through 12 on compatible devices using separately verified sideload/jailbreak
channels. This is a research goal, not a lowered production deployment floor.

## Distribution and qualification

- Mode A uses supported public APIs, store-compliant signing, entitlements and
  distribution. Its effective minimum is determined by current submission
  requirements, SDK, linked Exact host and demonstrated device compatibility.
  Reassess each release; never claim a fixed App Store floor indefinitely and
  never import Mode B-only code, entitlements or private APIs into Mode A.
- Mode B is separately built, signed and distributed outside the stores.
  Maintain the iOS/iPadOS 13.0-to-latest target as the SDK and store floor move.
  Preserve older deployment and compatible toolchain lanes rather than assuming
  the latest toolchain can still emit every artifact. TrollStore and jailbreak
  packages have distinct installation eligibility; a target range does not
  imply a signing exploit, jailbreak, device support or installability exists.
  Block unsupported channels explicitly. Never present availability as proven
  solely because a binary links or an OS is in the target range.
- Both modes share the Rust compositor, portable Contract and Exact UI host
  semantics. Privileged backend and packaging differences must be isolated,
  capability-gated and fail closed. Mode B is not a lower-quality, insecure or
  duplicate UI. Keep security, ownership, accessibility, performance and
  protocol correctness gates in both.

## Native design is version-specific

Use the platform's public native controls and OS-appropriate presentation,
with reusable availability-checked hosts and fallbacks, not parallel app
Contracts or hand-drawn imitations. Compare with stock apps on the same OS,
device, appearance and size class. iOS/iPadOS 13/14/15/16/17 require their own
pre-glass idioms; iPadOS 18 introduced its distinct tab/sidebar system;
26 and later use their contemporary native material and controls when available.
Do not backport Liquid Glass styling by default to earlier releases. Apply the
same principle to the other Apple platforms over time.

Consult the contemporaneous Apple design and UIKit references:
[13 design](https://developer.apple.com/videos/play/wwdc2019/808/),
[13 UIKit](https://developer.apple.com/videos/play/wwdc2019/224/),
[14 iPad](https://developer.apple.com/videos/play/wwdc2020/10105/),
[16 iPad](https://developer.apple.com/videos/play/wwdc2022/10009/),
[18 tab/sidebar](https://developer.apple.com/videos/play/wwdc2024/10147/),
[26 UIKit](https://developer.apple.com/videos/play/wwdc2025/284/).
Use the version-year map, authentic dated and archived Apple guidance, and
stock UI on the same OS/SDK/device rather than grading an old OS against today's
HIG. Verify actual graphics feature availability and CPU or GPU paths separately.
Update the map for new releases; never replace old generation references.

## Release evidence

Maintain a per-OS, per-mode, per-device-class and per-channel matrix:
targeted, build/link, install/launch, native visual/accessibility/input,
Wayland presentation/lifecycle, and distribution eligibility. Record the
exact SDK/toolchain, artifact hashes, runtime and hardware. Test the oldest
supported release and each distinct native design era, including light/dark,
portrait/landscape, adaptive layout, settings, navigation, text/input and
accessibility. Density is a release gate: measure native chrome/title offsets,
first useful control, visible rows and spacing against matching stock
references without shrinking touch targets or removing features. Deduplicate
equivalent screenshots; preserve meaningful before/after evidence.

When a simulator is retired, retain reproducible, lawful toolchain/build
recipes, availability tests and previously qualified artifacts with provenance.
Use compatible physical devices or available authorized older runtimes for
fresh qualification. Archived screenshots or compile-only checks are useful
but not fresh runtime proof. Missing runtimes, dependencies, compatible signing
or hardware remain explicitly blocked/unverified, not pass or silently dropped.
Never distribute an unqualified artifact or claim all versions verified.
