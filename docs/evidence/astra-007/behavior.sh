#!/bin/bash
# Reuse Exact's native layer fixture and the Swift harness in tests/date_picker.rs.
set -euo pipefail
[[ $(git rev-parse HEAD) == 93020e56fa92c815e833042b2a0d936bb9ef7b74 ]]
out=${1:?fresh directory}
mkdir "$out"
bash apple/tool/tests/navigation/hidden-tabs/visibility-layer.sh
python3 - "$out/main.swift" <<'PY'
from pathlib import Path
import sys
picker = Path("apple/swift/TimePicker.swift").read_text()
harness = Path("apple/tool/tests/DatePickerHarness.swift").read_text()
Path(sys.argv[1]).write_text(picker.replace("import UIKit", harness))
PY
xcrun --sdk macosx swiftc -j 1 -module-cache-path "$out/cache" apple/scene/PickerValue.swift "$out/main.swift" -o "$out/date-test"
shasum -a 256 "$out/date-test" |cut -d' ' -f1
for tz in Asia/Taipei America/Los_Angeles America/Sao_Paulo Asia/Kathmandu Pacific/Kiritimati Pacific/Pago_Pago Pacific/Apia; do
    TZ="$tz" "$out/date-test"
    echo "$tz exit 0"
done
