#!/usr/bin/env bash
# In-process shared Exact engine regression. No browser, network or socket required.
set -euo pipefail
app_root="$(cd "$(dirname "$0")/.." && pwd)"
exact_root="$(cd "${EXACT_ROOT:?Set EXACT_ROOT to a built Exact 3 checkout}" && pwd)"
export EXACT_TS_TOOLS_DIR="${EXACT_TS_TOOLS_DIR:?Set the pinned Exact TypeScript tools directory}"
test -x "$exact_root/target/debug/exact"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/app"
tar -C "$app_root" --exclude=target --exclude=.exact --exclude=node_modules --exclude=.git -cf - . | tar -x -C "$work/app"
# Test only: the hostless engine does not load the product's native provider.
# Keep the actual product source and all its shipping target declarations intact.
python3 - "$work/app" <<'PY'
import json, sys
from pathlib import Path
root=Path(sys.argv[1])
manifest=root/"app.json"
x=json.loads(manifest.read_text())
x["host"]={"web":x["host"]["web"]}
x["deploy"]["store"]={"web":x["deploy"]["store"]["web"]}
manifest.write_text(json.dumps(x,indent=2)+"\n")
p=root/"app.contract"
s=p.read_text()
# The pinned shared hostless runner does not implement image rotation. Replace
# only the four semantic reorder arrow sites, unrelated to profile operations.
for rotation, role in [("-90deg","up-chevron"),("90deg","chevron-down")]:
    before=f'image "symbol:forward-chevron" width=14 height=14 color="-exact-secondary-label" rotate="{rotation}"'
    assert s.count(before) in (0,2)
    s=s.replace(before,f'image "symbol:{role}" width=14 height=14 color="-exact-secondary-label"')
p.write_text(s)
PY
# Reuse the exact compiler/engine libraries already built by the pinned CLI.
args=()
while IFS= read -r dir; do args+=("-L" "dependency=$dir"); done < <(
  python3 - "$exact_root/target/debug" <<'PY'
from pathlib import Path
import sys
root=Path(sys.argv[1])
print("\n".join(sorted({str(p.parent) for p in root.rglob("*") if p.suffix in {".rlib",".so",".dylib"} and "linux-sdk" not in p.parts})))
PY
)
for crate in contract exact_core_link exact_core_plan exact_plan; do
  lib="$(python3 - "$exact_root/target/debug" "$crate" <<'PY'
import sys
from pathlib import Path
root=Path(sys.argv[1]); crate=sys.argv[2]
paths=[p for p in root.rglob("lib"+crate+"-*.rlib") if "linux-sdk" not in p.parts]
assert paths,f"Build the pinned Exact CLI first: missing {crate}"
print(max(paths,key=lambda p:p.stat().st_mtime))
PY
)"
  args+=("--extern" "$crate=$lib")
done
rustc --edition 2021 "${args[@]}" "$app_root/tests/profile-atomicity.rs" -o "$work/profile-atomicity"
"$work/profile-atomicity" "$work/app/app.contract"
