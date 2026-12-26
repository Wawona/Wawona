# Separate focus-scoped keyboard candidate and cache correctness

The verified real read-only and left-pointer gates are preserved. The scroll
candidate is separately gated. Keyboard requires its own distinct expiring
token, existing pointer lease, actual guest --keyboard-seat opt-in, strict
producer generation/surface scope and focus on the browser canvas. The host
tracks bounded physical evdev key transitions; the browser does not intercept
Ctrl/Alt/Meta shortcuts, Tab, Escape, composition, lock, media, function or OS
keys. Escape and blur release keyboard focus, reset any held keys and leave
pointer control separate. There is no document-wide key capture or raw key
logging.

Local Rust 1.100.1 fixture from a separate clean target: 21 library and 10 host
tests passed. Included distinct-token refusal, cross-controller refusal,
explicit negotiation, limited key allowlist and revocation. JS syntax checks
passed. Actual guest/client compile and browser proof remain pending hosted.

Hosted real gate now runs 24 profiles: Chromium/Firefox/WebKit x desktop and
emulated phone x read-only, pointer, scroll and keyboard opt-in. Keyboard
must receive actual focused wl_keyboard press and release before amber
pixels; an actual held key must be delivered, then released and keyboard
leave must produce purple pixels on Escape. Before/after focus and browser
shortcut tests must never send to seat. This proves a bounded physical-key
subset, not IME, composition, global shortcuts, full native touch or a
physical handset. All 24 profiles must pass; no unsupported claims.

## Build cache negative proof

With Cargo 1.100.1, two packages with identical name and source mtimes
1735689600 but different source content reused a shared target incorrectly:
A printed source-a; naive B printed source-a with no new compilation.
Cleaning only the local package then rebuilding B printed source-b. The
reproducible cache-source-identity.sh gate passed, including different
Git-content keys and corrected output. The workflow now keys actual compiler,
linker and native ABI package versions, fixed toolchain/profile/flags, full
external pins, lockfiles and immutable core source identity. Exact content
and linked receipt checks are required for local artifact reuse. Compatible
prefix restores invalidate workspace-local and guest-agent outputs but keep
pinned dependency objects. Manual dispatch remains clean. No claim from
blind target sharing or unverified remote cache speedup.
