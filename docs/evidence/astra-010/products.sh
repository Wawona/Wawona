#!/bin/bash
# Run in the clean product source worktree with the common cancellation profile.
set -euo pipefail
out=${1:?new output directory}
test "$WWN_APPLE_SMITHAY" = common-cancel
test "$(git -C "$EXACT_ROOT" rev-parse HEAD)" = 81f0fb5b55dda5f67ad267878988b08efb3db98a
mkdir "$out"
out=$(cd "$out" && pwd -P)
src="$EXACT_ROOT/target/skelios/simulator-wawona-core-release"
backend=.build/backend/iphonesimulator-common-cancel
for target in ios ipados; do
  dir="$out/$target"
  mkdir "$dir"
  rc=0
  cargo xtask build "$target" >"$dir/build.log" 2>&1 || rc=$?
  echo "cargo xtask build $target exit $rc" | tee "$dir/command.txt"
  if (( rc )); then tail -c 800 "$dir/build.log"; exit "$rc"; fi
  /bin/cp -cR "$src/Wawona.app" "$dir/"
  /bin/cp -c "$backend/lib/libwawona.a" "$dir/"
  cp "$src/Wawona.app.astra-receipt" "$src/link.map" "$src/product.json" "$backend/common.json" "$dir/"
  bash scripts/exact3-apple.sh verify simulator "$dir/Wawona.app"
  xcrun codesign --verify --strict "$dir/Wawona.app"
  xcrun vtool -show-build "$dir/Wawona.app/Wawona" >"$dir/version.txt"
  python3 docs/evidence/astra-005/check-xkb.py "$dir/Wawona.app/xkb" >"$dir/xkb.txt"
  (cd "$dir"; shasum -a 256 Wawona.app/{Info.plist,Wawona,app.ibc} Wawona.app.astra-receipt product.json link.map libwawona.a common.json >artifacts.sha256)
  python3 - "$dir" <<'PY'
import json, pathlib, plistlib, re, sys
d = pathlib.Path(sys.argv[1])
info = plistlib.loads((d/'Wawona.app/Info.plist').read_bytes())
assert sorted(info["UIDeviceFamily"]) == [1,2] and info["MinimumOSVersion"] == "17.0"
linked = (d/'link.map').read_text(errors='replace').split('# Dead Stripped Symbols:',1)[0]
members = re.findall(r'^\[ *\d+\] .*libwawona\.a\(([^)]+)\)$', linked, re.M)
smithay = sum(name.startswith("smithay-") for name in members)
assert smithay > 0
for sym in ['WWNCoreInjectTouchCancel','WWNCoreStartOwnedShm','WWNExactFrameworkPin']:
    assert re.search(r'\] _'+sym+'$',linked,re.M),sym
exe = (d/'Wawona.app/Wawona').read_bytes()
report = dict(families=info["UIDeviceFamily"], minimum=info["MinimumOSVersion"],
              executableBytes=len(exe), members=len(members), smithay=smithay,
              presentSites=(pathlib.Path('apps/wawona-exact3/app.contract').read_text()
                            .count('wayland-present testId="wwn.compositor.surface"')))
assert report["presentSites"] == 2
(d/'linked.json').write_text(json.dumps(report,indent=2)+'\n')
print(report)
PY
done
for target in ios ipados; do
  bash scripts/exact3-apple.sh verify simulator "$out/$target/Wawona.app"
done
cmp "$out/ios/Wawona.app/app.ibc" "$out/ipados/Wawona.app/app.ibc"
