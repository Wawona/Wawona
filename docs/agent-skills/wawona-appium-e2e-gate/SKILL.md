---
name: wawona-appium-e2e-gate
description: Gates headless Wayland/compositor tests and Appium E2E against Exact testIDs. Prefers Rust xtask drivers; GH Mode A UI remains Appium 2 per wawona-appium-ui-gh. Use when adding protocol, input, or Contract flows that need UI proof.
---

# Headless + Appium E2E gate (Wawona)

## When to invoke

- Wayland protocol, input routing, Exact Contract flows, or CI UI proof.
- Before claiming a Machines/Settings or Present scenario green.

## Rules

1. **Harness ownership**
   - **Headless compositor / domain:** Rust tests under `src/` / `tests/` / xtask. No sleep-based protocol asserts; use state, frame counters, or roundtrips.
   - **GitHub Mode A product UI:** Appium 2 (`Tests/appium/`, `ui-appium.yml`). Load skills `appium` + `wawona-appium`. Selectors `wwn.*` / Exact `testId`s. Tip app only (`wawona-test-tip-app`).
   - **Local dogfood / Mode B:** agent-device (and Exact agent for Exact chrome). Not a substitute for GH Appium.
   - **Target direction:** grow Rust WebDriver clients inside `xtask/` that speak W3C against the same Exact `testId`s. Do not add new JS/Python/Java **product** test frameworks; existing Appium suite stays until a Rust driver replaces it cell-by-cell.

2. **Determinism**
   - No `std::thread::sleep` as the assert. Poll WebDriver element state, Contract/agent events, or compositor counters with timeouts.
   - Catalog / Present proof: real surface evidence rules in `wawona-appium-ui-gh` still apply.

3. **Hard rejects**
   - Greenwash with osascript / host screencapture
   - Skipping Appium skills on red GH UI jobs
   - Inventing accessibility ids outside `wwn.*` / Contract `testId`
