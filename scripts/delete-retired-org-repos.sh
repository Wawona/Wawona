#!/usr/bin/env bash
# Permanently delete org repos retired by the host-Wayland pivot.
# Requires: gh auth with delete_repo scope.
#   unset GH_TOKEN
#   gh auth refresh -h github.com -s delete_repo,repo,workflow
set -euo pipefail
repos=(
  wwn-ssh
  wwn-waypipe
  wwn-uutils-rs
  wwn-toolchain
  wwn-fastfetch
  Relay
  Terminal
  Ghostty
  wwn-sileo-android
)
for r in "${repos[@]}"; do
  echo "Deleting Wawona/$r …"
  gh repo delete "Wawona/$r" --yes
done
echo "Done."
