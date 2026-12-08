---
name: rust-xtask-build
description: Standardizes pure-Rust build orchestration, cross-compilation, code signing, and ExactUI bundling via xtask. Use when modifying build scripts, CI workflows, or packaging steps.
---

# Build & Packaging Automation Rules
- **Pure-Rust Orchestration:** Keep build, bundling, and signing logic inside the workspace `xtask` crate rather than sprawling Bash/Python scripts.
- **Deterministic Tooling:** Parameterize SDK paths, target triples, and signing identities via environment variables or CLI flags with clear error messages when missing.
- **Asset & Contract Sync:** Ensure ExactUI Contract compilation/validation runs automatically before bundling platform targets.
