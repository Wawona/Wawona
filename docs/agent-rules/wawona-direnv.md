# Direnv and local signing

Tracked `.envrc` only runs `source_env_if_exists .envrc.local`. There is no
`use flake` and no Nix shell (`wawona-nix-free-cargo`). Local credentials
belong only in the ignored `.envrc.local` (copy `.envrc.local.example`).
Never put signing secrets in tracked files, xtask defaults, or logs.

`TEAM_ID` alone is insufficient for IPA export. Preserve the release check for
certificate, password, provisioning profile, signing method, and identity.
