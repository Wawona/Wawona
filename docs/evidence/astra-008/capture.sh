#!/bin/bash
set -euo pipefail
out="$PWD/.build/receipts/astra008-final/$1"
mkdir -p "$(dirname "$out")"; mkdir "$out"
backend="$PWD/.build/backend/iphonesimulator-common-cancel"
src="$EXACT_ROOT/target/skelios/simulator-wawona-core-release"
app="$src/Wawona.app"
gate=scripts/exact3-apple.sh
/bin/cp -cR "$app" "$out/"
cp "$app.astra-receipt" "$src/link.map" "$src/product.json" "$backend/common.json" "$out/"
/bin/cp -c "$backend/lib/libwawona.a" "$out/"
xcrun vtool -show-build "$out/Wawona.app/Wawona" > "$out/macho.txt"
python3 docs/evidence/astra-005/check-xkb.py "$out/Wawona.app/xkb" >"$out/xkb.log"
(cd "$out"
shasum -a 256 Wawona.app/{Info.plist,Wawona} Wawona.app.astra-receipt product.json link.map libwawona.a common.json >SHA256SUMS
shasum -a 256 -c SHA256SUMS
python3 - <<'PY'
import json,plistlib,hashlib,pathlib,re
p=pathlib.Path
b=p("Wawona.app/Wawona").read_bytes()
info=plistlib.loads(p("Wawona.app/Info.plist").read_bytes())
backend=json.loads(p("common.json").read_text())
product=json.loads(p("product.json").read_text())
assert info["MinimumOSVersion"]=="17.0" and sorted(info["UIDeviceFamily"])==[1,2]
assert product["executable_bytes"]==len(b) and backend["archive_bytes"]==p("libwawona.a").stat().st_size
assert "platform IOSSIMULATOR" in p("macho.txt").read_text()
assert backend["archive_sha256"]==hashlib.sha256(p("libwawona.a").read_bytes()).hexdigest()
pin=b'WWN_EXACT=3f3541f419f6061d67e5f988291e70215fa776bd\x00'
key=b'WWN_SMITHAY=9cb977acc4f1a2e3560c8d94290a0b9a016f8650e197d09ac3cebef3ef44c334;WWN_PRODUCT='
record=pin+key+backend['product'].encode()
for content in [b,p("libwawona.a").read_bytes()]:
 assert content.count(record)==1 and content.count(pin)==1
symbols=p("link.map").read_text(errors="surrogateescape").split("# Dead Stripped Symbols:",1)[0]
members=re.findall(r'^\[ *\d+\] .*libwawona\.a\((smithay-.*)\)$',symbols,re.M)
assert members
assert all(re.search(r'\] _'+s+'$',symbols,re.M) for s in ['WWNCoreInjectTouchCancel','WWNCoreStartOwnedShm','WWNExactFrameworkPin'])
print(len(b),info["UIDeviceFamily"],info["MinimumOSVersion"],len(members),backend['product'])
PY
)
