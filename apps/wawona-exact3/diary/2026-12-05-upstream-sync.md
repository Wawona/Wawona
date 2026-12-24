# Upstream expo/exact sync (2026-12-05)

## Remotes
- `origin` = `git@github.com:Wawona/exact.git` (Wawona fork)
- `upstream` = `https://github.com/expo/exact.git`
- Default branch on fork: `main`. Wawona working branch: `platforms/matrix`.

## Result
- Merge commit: `3b9027bea` on `platforms/matrix` and `sync/upstream-main-20251205-b`.
- Ahead of `upstream/main` by 25 commits (Wawona platform-matrix + apps/wawona). Behind: 0.
- Pulled ~6977 upstream commits since merge-base `5434f4325` (2026-11-10).

## Conflicts (prefer upstream host)
1. Deleted old ExactKit paths upstream relocated (`Transfers`, `AudioSession` → ExactAudioHost, `ExactTools` → ExactToolDoor, `SoundModule` → ExactSound, plus Navigation*/Gradient/SvgScene/RasterLoader siblings).
2. `host/linux/src/presenter/check.rs` (+ tests) moved to `host/painted/src/presenter/` after upstream renamed linux presenter → painted.

## Preserved
- `apps/wawona` Contract + apple/windows/data hosts
- AsteroidOS host, Windows Caltrain path, `docs/platforms.md`, `docs/wawona-exact-chrome.md`

## Verify / blockers
- Contract build needs Rust `1.100.1` via rustup on PATH.
- Apple tip (`bun host/apple/build.mjs wawona-apple`) not run in this pass (cold compiler + time).
- Local stashes remain: `wawona-wip-pre-upstream-checkout`, `wip-before-upstream-sync-20261205` (uncommitted WIP; re-apply carefully).
- Incomplete parallel worktree tip `sync/upstream-main-20251205` (3 cherry-picks only) is superseded by `sync/upstream-main-20251205-b`.
