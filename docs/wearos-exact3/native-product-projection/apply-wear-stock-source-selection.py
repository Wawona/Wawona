#!/usr/bin/env python3
"""Preserve production source-set parity for the generic stock host."""
from pathlib import Path
import sys
root=Path(sys.argv[1])
base=root/"android/hybrid/app/src/main/java/exact/android"
old=base/"nativeviews/WearStockCatalogHostStub.kt"
new=base/"WearStockCatalogHostStub.kt"
assert old.is_file() and not new.exists()
old.rename(new)
p=root/"android/hybrid/build.sh"
s=p.read_text()
old="    if [ \"$has_native_views\" = \"1\" ] && [ \"$base\" = \"ExactNativeViewHostStub.kt\" ]; then\n        continue\n    fi"
new="    if [ \"$has_native_views\" = \"1\" ]; then\n        case \"$base\" in\n            ExactNativeViewHostStub.kt|WearStockCatalogHostStub.kt) continue ;;\n        esac\n    fi"
assert s.count(old)==1
p.write_text(s.replace(old,new,1))
