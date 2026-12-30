#!/usr/bin/env python3
"""Measure the native Wear machine list from real uiautomator dumps.

Usage:
  wear_list_measure.py PKG WM_SIZE_TXT WM_DENSITY_TXT BEFORE_XML AFTER_XML

Reads only what the device reported. Prints one JSON document and exits
non-zero when the list is missing, duplicated, or did not actually move.
Rows are the stock Compose Material Buttons whose accessible label carries
the "name, status" form used by the existing carrier verifier.
"""
import json
import re
import sys
import xml.etree.ElementTree as ET

MIN_SCROLL_PX = 8


def screen(wm_size, wm_density):
    size = re.search(r"(?:Override|Physical) size:\s*(\d+)x(\d+)", wm_size)
    dens = re.search(r"(?:Override|Physical) density:\s*(\d+)", wm_density)
    if not size or not dens:
        raise SystemExit("WEAR_MEASURE_FAILURE unreadable wm size/density")
    w, h = map(int, size.groups())
    return w, h, int(dens.group(1)) / 160.0


def rows(path, pkg):
    found = []
    for n in ET.parse(path).iter("node"):
        if n.get("package") != pkg or n.get("class") != "android.widget.Button":
            continue
        if n.get("clickable") != "true":
            continue
        label = n.get("content-desc", "") or n.get("text", "")
        if "," not in label:
            continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4 or b[2] <= b[0] or b[3] <= b[1]:
            continue
        found.append({"label": label, "bounds": b})
    return found


def summarize(found, w, h, scale):
    on = [r for r in found if r["bounds"][3] > 0 and r["bounds"][1] < h]
    full = [r for r in on if r["bounds"][1] >= 0 and r["bounds"][3] <= h]
    on.sort(key=lambda r: r["bounds"][1])
    first = on[0] if on else None
    return {
        "visibleRowCount": len(on),
        "fullyVisibleRowCount": len(full),
        "firstVisibleRow": None if first is None else {
            "label": first["label"],
            "topPx": first["bounds"][1],
            "topFraction": round(first["bounds"][1] / h, 4),
            "topDp": round(first["bounds"][1] / scale, 1),
        },
        "rows": [{
            "label": r["label"],
            "bounds": r["bounds"],
            "widthPx": r["bounds"][2] - r["bounds"][0],
            "heightPx": r["bounds"][3] - r["bounds"][1],
            "widthDp": round((r["bounds"][2] - r["bounds"][0]) / scale, 1),
            "widthFraction": round((r["bounds"][2] - r["bounds"][0]) / w, 4),
        } for r in on],
    }


def scroll_delta(before, after):
    tops = {r["label"]: r["bounds"][1] for r in before}
    deltas = [tops[r["label"]] - r["bounds"][1] for r in after if r["label"] in tops]
    moved = max((abs(d) for d in deltas), default=0)
    entered = sorted({r["label"] for r in after} - set(tops))
    left = sorted(set(tops) - {r["label"] for r in after})
    return {"maxRowMovePx": moved, "rowsEntered": entered, "rowsLeft": left}


def main(argv):
    if len(argv) != 6:
        raise SystemExit(__doc__)
    pkg, size_txt, dens_txt, before_xml, after_xml = argv[1:]
    with open(size_txt) as f1, open(dens_txt) as f2:
        w, h, scale = screen(f1.read(), f2.read())
    before, after = rows(before_xml, pkg), rows(after_xml, pkg)
    for name, found in (("before", before), ("after", after)):
        labels = [r["label"] for r in found]
        if not found:
            raise SystemExit(f"WEAR_MEASURE_FAILURE no native machine rows {name} scroll")
        if len(labels) != len(set(labels)):
            raise SystemExit(f"WEAR_MEASURE_FAILURE duplicate row labels {name} scroll (second list?)")
    delta = scroll_delta(before, after)
    out = {
        "screenPx": [w, h],
        "densityScale": scale,
        "before": summarize(before, w, h, scale),
        "after": summarize(after, w, h, scale),
        "scroll": delta,
    }
    print(json.dumps(out, indent=2))
    if delta["maxRowMovePx"] < MIN_SCROLL_PX and not delta["rowsEntered"]:
        print(f"WEAR_MEASURE_FAILURE list did not scroll (max move {delta['maxRowMovePx']}px)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
