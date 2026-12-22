---
name: wawona-native-lifecycle
description: Exact owns the macOS application lifecycle. Wawona modules must return from initialization and must not call NSApp.run or replace the application delegate.
---

# Native application lifecycle

Exact `main` installs the delegate and owns `NSApp.run()`. A Wawona module loaded during static initialization must start its session and return.

## Reject

- `app.run()` or `NSApplication.shared.run()` from module initialization
- Replacing `NSApp.delegate` from that same path
- `exit` after a successful return to Exact `main`

## Check

Launch the packaged host. The process must still be alive after initialization, the host window must have nonzero WindowServer bounds, and the onscreen flag must be present. A registered 0x0 window is a failed launch, including when AppKit geometry and Metal readback look valid.

Laws 869-886 live in `engineering-verification.mdc`.
