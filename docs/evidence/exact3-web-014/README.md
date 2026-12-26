# Gecko scroll and browser zoom regression correction

[Failed exact run 51905286511](https://github.com/Wawona/Wawona/actions/runs/51905286511)
[Original failure evidence](https://github.com/Wawona/Wawona/actions/runs/51905286511/artifacts/17896440220)

Chromium and WebKit produced the expected real scroll-driven cyan frames on
desktop and phone. Firefox desktop emitted unexpected axis values after a
native Ctrl-wheel zoom; Firefox phone inherited a changed viewport/zoom and
failed Connect with the placeholder intercepting pointer events. All six
read-only and six pointer-only profiles passed. Scroll as a cross-browser
gate did not pass. Do not advertise global scroll support.

The new harness launches a fresh browser process per profile. It records
actual native WheelEvent mode and deltas, computes the exact ordered
independent expected axis sequence, verifies the browser sends exactly the
eligible normalized deltas, and atomically writes a fixture-only expectation
before observing any client result. The separate real Wayland client only
commits cyan after its actual wl_pointer callback sequence equals every
expected axis and the previous buffer is released. This is not a
positive-only or post-hoc expectation. The receipt independently compares
raw client callback logs to the recorded browser expectation.

Actual outside-image wheel and protected Ctrl-wheel are negative gates.
The protected zoom is after causal scroll and keyboard tests; no remote
axis sends or client callbacks may change. A separate DOM modifier test
verifies the event is not cancelled even when the browser owns a native
gesture before DOM dispatch. New browser process isolates native zoom from
the next profile. The native form no longer shrinks/overlaps the client
stage in a small viewport, and the explanatory placeholder is noninteractive.

Local syntax checks passed, and actual Wayland test-client source compiled
against pinned direct dependencies (Rust 1.100.1, wayland-client 0.31.15,
wayland-protocols 0.32.13, tempfile 3.27.0, anyhow 1.0.105). The full product
locked build and actual browser runtime proof remain a hosted gate.
