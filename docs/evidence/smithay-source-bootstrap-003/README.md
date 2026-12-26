# Three-host source-only Smithay bootstrap verified

Source commit `78e22256d38eff61492ede3d9b7c183a9c61d7cb`. [Run 51950649503](https://github.com/Wawona/Wawona/actions/runs/51950649503): Linux, macOS, Windows source-only tests and independent compare job all passed.

All three exact artifact archives were downloaded and matched hosted ZIP digests. Each contained actual source bootstrap CLI results, clean materialization into two directories, existing-tree verification, negative checks and raw tracked input byte receipt. Independent audit compared every one of 270 file hashes across all CLI manifests and recomputed the identical tree hash `37d15fa5feb28fb7cafd35df585cd4eb08ddee2bfe25276a3f2d87401deae7e3` per host. Source key, archive, patch, bootstrap implementation and unchanged root lock hashes match on all hosts. The full receipt includes per-file hashes and original artifact file/ZIP digests.

| Host | Fresh materialize | No-op verify |
|---|---:|---:|
| Ubuntu 24.04 | 33.812 ms | 18.947 ms |
| macOS 15 | 288.984 ms | 52.728 ms |
| Windows Server 2022 | 246.115 ms | 34.717 ms |

Single-hosted-run timing only, not a hardware benchmark. Same-mtime corruption, missing/extra file, incorrect archive/patch/lock, offline cache and unchanged root lock checks passed on all 3. Symlink refusal was exercised on Linux/macOS; not exercised on Windows, and no Windows symlink pass is claimed. The actual dedicated Rust executable was verified on all three. Ordinary full xtask compatibility passed Linux/macOS only; Windows full product xtask remains outside the verified scope. Root Cargo.toml and Cargo.lock contents remain unchanged.

No platform compositor/runtime, GPU, physical touch, multitouch, IME or Windows portable-I/O profile claim. Actual Web native touch proof is separate in exact3-web-023. A verified stock source-only tool is not admission of the remaining platform patch stacks.
