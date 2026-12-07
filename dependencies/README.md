# Wawona dependencies

Wawona builds without Nix. Native C dependencies are slices under
`.deps/<sdk>`, produced by `cargo xtask deps get <sdk> --build` from the pinned
recipes in `deps.sources.toml` (upstream tarball, sha256, sources, defines),
or fetched prebuilt from `deps.lock`. SDK pins live in `toolchain.toml`.

What remains here:

| Path | Purpose |
|---|---|
| `clients/wawona-tools/` | Rust test clients (headless, graphics smoke, keyboard test, CLI) |
| `patches/` | Crate patches for watchOS / tvOS (no fork, no exec) |
| `tests/` | Graphics driver policy check and must-pass lists |
| `tools/vphone-patches/` | vphoned accessibility patch for the Mode B lab |
| `gradle-deps.json`, `init.gradle` | Offline Gradle mirror for Android |
| `generators/android-icon-contract.md` | Android icon asset contract |

See `docs/compilation.md`.
