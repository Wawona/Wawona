---
name: wawona-direnv
description: Wawona direnv and local Apple signing boundaries (no Nix shell).
---

# Direnv and local signing

Tracked `.envrc` sources the ignored `.envrc.local` and nothing else. No
`use flake`. Keep signing inputs out of Git. Signed IPA exports require all
signing inputs, not just `TEAM_ID`. Rule: `docs/agent-rules/wawona-direnv.md`.

## Local source staging

When staging a local product source, exclude root `build`, `target`,
`.build`, `.direnv`, `.cache`, `.git`, `.derivedData*`, `.deps`,
`.artifacts`, and `.agent-device`. These generated outputs added about
11 GB to a measured snapshot and left stale DerivedSources links. Keep
untracked product sources.

Host Swift Keychain tests need access outside the execution sandbox. All 40
passed with that access; the sandboxed attempt failed secret round-trips.
