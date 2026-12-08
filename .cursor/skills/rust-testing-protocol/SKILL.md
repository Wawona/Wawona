---
name: rust-testing-protocol
description: Enforces deterministic unit, state-machine, and bridge serialization tests for Wawona. Use when adding features, fixing bugs, or refactoring compositor state.
---

# Testing & Verification Rules
- **State-Machine Purity:** Keep Wayland surface lifecycle and window-management logic decoupled from GPU/OS backends so it can be unit-tested headlessly.
- **Bridge Contract Tests:** Add serialization round-trip tests for any view-model or event payload crossing between Rust and ExactUI.
- **No Unchecked Panics:** Tests may use `.unwrap()`, but library and binary targets must propagate errors cleanly.
