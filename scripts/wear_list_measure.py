#!/usr/bin/env python3
"""Measure the native Wear machine list from real uiautomator dumps.

Usage:
  wear_list_measure.py [--rows=machine|native] [--allow-fit] PKG WM_SIZE_TXT
                       WM_DENSITY_TXT BEFORE_XML AFTER_XML
                       [BEFORE_PNG AFTER_PNG [TRANSFORM_LOG]]

--rows=native measures every clickable native (no resource-id) Button at
least 40% of the screen wide, such as the Settings section rows.
--allow-fit accepts a list that did not move only when every row was fully
visible both before and after the swipe (the content fits the screen).

Reads only what the device reported. Prints one JSON document and exits
non-zero when the list is missing, duplicated, or did not actually move.
Rows are the stock Compose Material Buttons whose accessible label carries
the "name, status" form used by the existing carrier verifier.

uiautomator clips bounds to the screen, so a row is fully visible only when
its bounds touch neither the top nor the bottom screen edge, and lie inside
the app root (pkg:id/wawona-root) and the scroll view holding the rows. The stock edge
transformation scales a row inside its (unscaled) accessibility bounds, so
painted widths come from the screenshots: the widest run of non-background
pixels on any scanline inside each row's bounds. TRANSFORM_LOG holds the
renderer's "Row transform ... scale=" lines (round screens only).
"""
import json
import re
import struct
import sys
import xml.etree.ElementTree as ET
import zlib
from collections import Counter

MIN_SCROLL_PX = 8


def screen(wm_size, wm_density):
    size = re.search(r"(?:Override|Physical) size:\s*(\d+)x(\d+)", wm_size)
    dens = re.search(r"(?:Override|Physical) density:\s*(\d+)", wm_density)
    if not size or not dens:
        raise SystemExit("WEAR_MEASURE_FAILURE unreadable wm size/density")
    w, h = map(int, size.groups())
    return w, h, int(dens.group(1)) / 160.0


def rows(path, pkg, kind="machine", screen_w=0):
    found = []
    for n in ET.parse(path).iter("node"):
        if n.get("package") != pkg or n.get("class") != "android.widget.Button":
            continue
        if n.get("clickable") != "true":
            continue
        label = n.get("content-desc", "") or n.get("text", "")
        if kind == "machine" and "," not in label:
            continue
        if kind == "native" and (not label or n.get("resource-id", "").startswith(pkg + ":id/")):
            continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4 or b[2] <= b[0] or b[3] <= b[1]:
            continue
        if kind == "native" and (b[2] - b[0]) * 10 < screen_w * 4:
            continue
        found.append({"label": label, "bounds": b})
    return found


def read_png(path):
    """Decode an 8-bit RGB/RGBA non-interlaced PNG (adb screencap) without PIL."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"WEAR_MEASURE_FAILURE not a PNG: {path}")
    pos, idat, w = 8, b"", None
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", chunk)
            if depth != 8 or ctype not in (2, 6) or interlace:
                raise SystemExit(f"WEAR_MEASURE_FAILURE unsupported PNG format: {path}")
            bpp = 3 if ctype == 2 else 4
        elif kind == b"IDAT":
            idat += chunk
        pos += 12 + length
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append([tuple(line[x * bpp:x * bpp + 3]) for x in range(w)])
        prev = line
    return rows


def painted_widths(png, found):
    """Painted extent of each row inside its own bounds, against the list background."""
    img = read_png(png)
    h, w = len(img), len(img[0])
    def inside(y):
        return any(r["bounds"][1] <= y < r["bounds"][3] for r in found)
    band = [img[y][x] for y in range(h) if not inside(y) for x in range(w // 2 - 4, w // 2 + 5)]
    bg = Counter(band).most_common(1)[0][0] if band else img[h // 2][2]
    def differs(p):
        return sum(abs(p[k] - bg[k]) for k in range(3)) > 30
    out = {}
    for r in found:
        l, t, rr, b = r["bounds"]
        best, lines = 0, 0
        for y in range(max(t, 0), min(b, h)):
            xs = [x for x in range(max(l, 0), min(rr, w)) if differs(img[y][x])]
            if xs:
                lines += 1
                best = max(best, xs[-1] - xs[0] + 1)
        out[r["label"]] = {"paintedWidthPx": best, "paintedHeightPx": lines}
    return out


def transform_log(path):
    pat = re.compile(r"Row transform topPx=(-?\d+) bottomPx=(-?\d+) viewportPx=(\d+) scale=([0-9.]+) label=(.*)$")
    latest = {}
    for line in open(path, encoding="utf-8", errors="replace"):
        m = pat.search(line.rstrip("\n"))
        if m:
            latest[m.group(5)] = {"topPx": int(m.group(1)), "bottomPx": int(m.group(2)),
                                  "viewportPx": int(m.group(3)), "scale": float(m.group(4))}
    return latest


def root_span(path, pkg, h, rows=()):
    """Vertical span a row must lie in to be fully visible: the app root,
    narrowed to the scroll view that holds the rows. Exact reports scrolled
    rows with unclipped bounds, so a row under a Canvas header (Settings on
    square, run 52683956162) is not visible even though it is on screen."""
    top, bottom = 0, h
    scrolls = []
    for n in ET.parse(path).iter("node"):
        if n.get("package") != pkg:
            continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4:
            continue
        if n.get("resource-id") == pkg + ":id/wawona-root":
            top, bottom = b[1], b[3]
        elif n.get("class") == "android.widget.ScrollView":
            scrolls.append(b)
    def holds(b):
        return sum(1 for r in rows if b[0] <= (r["bounds"][0] + r["bounds"][2]) / 2 <= b[2] and
                   b[1] <= (r["bounds"][1] + r["bounds"][3]) / 2 <= b[3])
    best = max(scrolls, key=lambda b: (holds(b), -(b[3] - b[1])), default=None)
    if best is not None and holds(best):
        top, bottom = max(top, best[1]), min(bottom, best[3])
    return top, bottom


def summarize(found, w, h, scale, painted=None, root=None):
    top, bottom = root or (0, h)
    on = [r for r in found if r["bounds"][3] > 0 and r["bounds"][1] < h]
    # Bounds are clipped to the screen: touching an edge means part of the row is off screen.
    full = [r for r in on if r["bounds"][1] > 0 and r["bounds"][3] < h and
            r["bounds"][1] >= top and r["bounds"][3] <= bottom]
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
        "rows": [dict({
            "label": r["label"],
            "bounds": r["bounds"],
            "centerYFraction": round((r["bounds"][1] + r["bounds"][3]) / 2 / h, 4),
            "fullyVisible": r in full,
            "widthPx": r["bounds"][2] - r["bounds"][0],
            "heightPx": r["bounds"][3] - r["bounds"][1],
            "widthDp": round((r["bounds"][2] - r["bounds"][0]) / scale, 1),
            "widthFraction": round((r["bounds"][2] - r["bounds"][0]) / w, 4),
        }, **((painted or {}).get(r["label"], {}))) for r in on],
    }


def scroll_delta(before, after):
    tops = {r["label"]: r["bounds"][1] for r in before}
    deltas = [tops[r["label"]] - r["bounds"][1] for r in after if r["label"] in tops]
    moved = max((abs(d) for d in deltas), default=0)
    entered = sorted({r["label"] for r in after} - set(tops))
    left = sorted(set(tops) - {r["label"] for r in after})
    return {"maxRowMovePx": moved, "rowsEntered": entered, "rowsLeft": left}


def main(argv):
    argv = list(argv)
    kind, allow_fit = "machine", False
    while len(argv) > 1 and argv[1].startswith("--"):
        flag = argv.pop(1)
        if flag in ("--rows=machine", "--rows=native"):
            kind = flag.split("=", 1)[1]
        elif flag == "--allow-fit":
            allow_fit = True
        else:
            raise SystemExit(__doc__)
    if len(argv) not in (6, 8, 9):
        raise SystemExit(__doc__)
    pkg, size_txt, dens_txt, before_xml, after_xml = argv[1:6]
    pngs = argv[6:8]
    log = argv[8] if len(argv) == 9 else None
    with open(size_txt) as f1, open(dens_txt) as f2:
        w, h, scale = screen(f1.read(), f2.read())
    before, after = rows(before_xml, pkg, kind, w), rows(after_xml, pkg, kind, w)
    for name, found in (("before", before), ("after", after)):
        labels = [r["label"] for r in found]
        if not found:
            raise SystemExit(f"WEAR_MEASURE_FAILURE no native machine rows {name} scroll")
        if len(labels) != len(set(labels)):
            raise SystemExit(f"WEAR_MEASURE_FAILURE duplicate row labels {name} scroll (second list?)")
    delta = scroll_delta(before, after)
    painted = [painted_widths(p, f) for p, f in zip(pngs, (before, after))] or [None, None]
    out = {
        "screenPx": [w, h],
        "densityScale": scale,
        "before": summarize(before, w, h, scale, painted[0], root_span(before_xml, pkg, h, before)),
        "after": summarize(after, w, h, scale, painted[1], root_span(after_xml, pkg, h, after)),
        "scroll": delta,
    }
    if log is not None:
        out["rowTransforms"] = transform_log(log)
    fits = (out["before"]["fullyVisibleRowCount"] == out["before"]["visibleRowCount"] == len(before) and
            out["after"]["fullyVisibleRowCount"] == out["after"]["visibleRowCount"] == len(after) and
            not delta["rowsEntered"] and not delta["rowsLeft"])
    out["scroll"]["contentFits"] = fits
    if delta["maxRowMovePx"] < MIN_SCROLL_PX and not delta["rowsEntered"]:
        if allow_fit and fits:
            print(json.dumps(out, indent=2))
            return 0
        print(json.dumps(out, indent=2))
        print(f"WEAR_MEASURE_FAILURE list did not scroll (max move {delta['maxRowMovePx']}px)", file=sys.stderr)
        return 1
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
