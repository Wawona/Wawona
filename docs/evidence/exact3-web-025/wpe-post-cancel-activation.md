# WPE native activation after cancellation: engine-specific diagnostic

The isolated actual product run 51987222595 independently proved all six actual cancellation paths and failed only the subsequent separate touch release in the two WPE WebKit desktop/phone profiles. This was diagnosed on plain native HTML controls, without Wawona, using Playwright 1.62.0 WebKit 26.5 headless WPE. The same native injected contact starts/cancels on a canvas with pointer capture and touch-action:manipulation. After cancel, real mouse down/up reaches a visible native button, but no click; normal native touch down/up and compatibility mouse down/up likewise no click. Three repeated separate clicks, three taps, one-second wait, a subsequent ordinary tap on canvas, or native touchEnd after cancellation did not restore click in this engine diagnostic. Native Enter reliably emits trusted keydown and trusted click. No DOM event injection.

The candidate helper was exercised locally on the actual pinned engine. Exact returned event trace:

```json
{"mouse":[{"type":"mousedown","trusted":true,"targetIsButton":true,"key":null},{"type":"mouseup","trusted":true,"targetIsButton":true,"key":null}],"activation":"trusted keyboard click after WPE mouse click suppression","keyboard":[{"type":"keydown","trusted":true,"targetIsButton":true,"key":"Enter"},{"type":"click","trusted":true,"targetIsButton":true,"key":null}]}
```

The revised real-product harness still attempts and observes a genuine mouse click on the actual release control, then uses real Enter only if no native click arrives. It requires trusted keyboard click and the actual separate grant release, post-release native touch-to-pointer behavior without wl_touch leak, pointer release, revocation, and disconnect/lifecycle. Scope: WPE post-cancel pointer/touch button activation remains unverified and blocked by the engine diagnostic. No claim about physical Safari/iOS or native hardware. No product workaround or altered authorization path. The scoped isolated push reruns just the two previously failed WebKit touch profiles; existing 28 complete profiles and raw six cancellation traces remain immutable.
