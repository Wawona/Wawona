#!/bin/bash
# From the product source at the recorded build commit after capture.sh.
set -euo pipefail
work=${1:?fresh directory}
mkdir "$work"
work=$(cd "$work" && pwd -P)
gate=scripts/exact3-apple.sh
good=.build/receipts/astra008-final/ios
old=.build/receipts/astra005/ios
backend=.build/backend/iphonesimulator-common-cancel
exe="$good/Wawona.app/Wawona"
reject() {
    local name=$1 reason=$2 rc=0
    shift 2
    "$@" >"$work/$name.log" 2>&1 || rc=$?
    [[ $rc == 1 ]] && grep -Fq "$reason" "$work/$name.log" || { tail -c 280 "$work/$name.log"; exit 1; }
    echo "$name exit $rc ($reason)"
}
reject unsupported 'unsupported Apple Smithay profile' env WWN_APPLE_SMITHAY=windows "$gate" preflight simulator
reject device 'simulator only' "$gate" preflight device
reject wrong-checkout 'framework HEAD differs' env EXACT_ROOT="$PWD/../exact005-tests" "$gate" preflight simulator
reject default 'requires explicit opt-in' env -u WWN_APPLE_SMITHAY "$gate" verify simulator "$good/Wawona.app"
reject old-product 'wrong common profile or product' "$gate" verify simulator "$old/Wawona.app"
mkdir -p "$work/backend/lib"
cp "$backend/common.json" "$work/backend/"
ln -s "$PWD/.build/backend/iphonesimulator/lib/libwawona.a" "$work/backend/lib/libwawona.a"
reject old-archive 'common backend mismatch' python3 -B scripts/apple_smithay.py identity "$work/backend" "$exe"
/bin/cp -cR "$good/Wawona.app" "$work/"
cp "$good/Wawona.app.astra-receipt" "$work/"
ln -s "$PWD/$good/libwawona.a" "$work/libwawona.a"
cp "$good/common.json" "$work/common.json"
cp "$old/link.map" "$work/link.map"
reject old-map 'link map uses wrong' "$gate" verify simulator "$work/Wawona.app"
cp "$good/link.map" "$work/link.map"
python3 - "$work/link.map" <<'PYTHON'
from pathlib import Path
import sys
p=Path(sys.argv[1])
data=p.read_bytes()
assert b"libwawona.a(wawona-" in data
p.write_bytes(data.replace(b"libwawona.a(wawona-", b"libwawona.a(absent-", 1))
PYTHON
reject wrong-member 'link map members differ' "$gate" verify simulator "$work/Wawona.app"
cp "$good/link.map" "$work/link.map"
cp "$old/Wawona.app.astra-receipt" "$work/"
reject old-receipt 'receipt differs' "$gate" verify simulator "$work/Wawona.app"
cp "$good/Wawona.app.astra-receipt" "$work/"
printf 'changed' >> "$work/Wawona.app/xkb/symbols/us"
reject changed-xkb 'receipt differs' "$gate" verify simulator "$work/Wawona.app"
"$gate" verify simulator "$good/Wawona.app"
echo "intact iOS product exit 0"
"$gate" verify simulator .build/receipts/astra008-final/ipados/Wawona.app
echo "intact iPadOS product exit 0"
