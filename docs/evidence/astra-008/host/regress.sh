#!/bin/bash
set -eu
out=$1
mkdir "$out"
export WWN_APP="$PWD/.build/receipts/astra008-final/ios/Wawona.app"
unset WWN_APPLE_SMITHAY
(cd Tests/ios-xcuitest && python3 -B -m unittest -v test_handshake) >"$out/tests.log" 2>&1
rc=0
env -u WWN_SMITHAY_BOOTSTRAP scripts/probe-apple-core.sh "$out/stock" >"$out/stock.log" 2>&1 || rc=$?
echo "stock exit $rc"; test "$rc" = 1
grep -F 'framed expected exactly one cancel' "$out/stock/restart.json"
scripts/probe-apple-core.sh "$out/common" >"$out/common.log" 2>&1
echo "common exit 0"
python3 - "$out" <<'PY'
import json,sys
from pathlib import Path
out=Path(sys.argv[1])
def load(mode,f):return json.loads((out/mode/(f+'.json')).read_text())
for mode in ['stock','common']:
 b=load(mode,'build')
 r=load(mode,'restart')
 a=load(mode,'abi')
 assert b['wawona']==json.loads(Path('.build/receipts/astra008-final/ios/common.json').read_text())['product']
 assert a['library_sha256']==b['wawona_artifact']['sha256']
 assert all(s['unlinked_at_stop'] and s['contender_rejected'] and s['clients_after_disconnect']==0 for s in a['sessions'])
 print(mode, a['library_sha256'],b['touch_sha256'],[e['type'] for e in r['touch_events']].count('cancel'),r['touch_frame_offsets'],r['errors'])
assert load('common','build')['source']['source_key']==json.loads(Path('.build/receipts/astra008-final/ios/common.json').read_text())['source']['source_key']
PY
