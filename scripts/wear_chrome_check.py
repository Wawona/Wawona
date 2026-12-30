#!/usr/bin/env python3
"""Stock Wear chrome the native host paints around the Exact list.

usage: wear_chrome_check.py timetext <dump.xml> <screen.png> <pkg>
       wear_chrome_check.py edge <dump.xml> <screen.png> <pkg> <density>

timetext: stock TimeText sits along the top edge, centred (the reference:
[195,6][259,42] on 454 px round, [148,7][212,43] on 360 px square). Asserts
light text pixels in the top 11 % band across the middle 30 % of the screen,
where neither the list nor the title band paints (run 52723059915 had none).

edge: at the list's end, Add Machine is a native stock EdgeButton (a Compose
Button with no Canvas resource id), at least 60 % of the screen wide, at
least 55 dp high, reaching the bottom 15 % of the screen, and painted.
"""
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wear_list_measure import read_png  # noqa: E402


def nodes(path, pkg):
    out = []
    for n in ET.parse(path).iter("node"):
        if n.get("package") != pkg:
            continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4 or b[2] <= b[0] or b[3] <= b[1]:
            continue
        out.append({"label": n.get("content-desc", "") or n.get("text", ""), "class": n.get("class", ""),
                    "rid": n.get("resource-id", ""), "bounds": b})
    return out


def fail(msg):
    print("WEAR_CHROME_FAILURE " + msg, file=sys.stderr)
    sys.exit(1)


def main():
    kind, dump, png, pkg = sys.argv[1:5]
    img = read_png(png)
    h, w = len(img), len(img[0])
    ns = nodes(dump, pkg)
    if kind == "timetext":
        band = [(x, y) for y in range(0, int(h * 0.11)) for x in range(int(w * 0.35), int(w * 0.65))
                if sum(img[y][x]) > 360]
        node = next((n["bounds"] for n in ns if n["bounds"][3] <= h * 0.15 and n["bounds"][1] < h * 0.05
                     and abs((n["bounds"][0] + n["bounds"][2]) / 2 - w / 2) < w * 0.1), None)
        report = {"timeTextLightPx": len(band), "timeTextNode": node,
                  "timeTextExtent": band and [min(p[0] for p in band), min(p[1] for p in band),
                                              max(p[0] for p in band) + 1, max(p[1] for p in band) + 1]}
        print(json.dumps(report))
        if len(band) < 40:
            fail(f"no TimeText along the top edge ({len(band)} light px in the top band)")
    elif kind == "edge":
        density = float(sys.argv[5])
        add = next((n for n in ns if n["label"].lower() == "add machine"), None)
        if not add:
            fail("no Add Machine at the list's end")
        if add["class"] != "android.widget.Button":
            # Stock names the icon inside the Button; the Button around it is the control.
            al, at, ar, ab = add["bounds"]
            owners = [n for n in ns if n["class"] == "android.widget.Button" and n["bounds"][0] <= al and n["bounds"][1] <= at
                      and n["bounds"][2] >= ar and n["bounds"][3] >= ab]
            if owners:
                add = min(owners, key=lambda n: (n["bounds"][2] - n["bounds"][0]) * (n["bounds"][3] - n["bounds"][1]))
        l, t, r, b = add["bounds"]
        report = {"edgeButton": add["bounds"], "class": add["class"], "rid": add["rid"]}
        bg = img[h // 2][2]
        painted = [x for x in range(max(l, 0), min(r, w)) if sum(abs(img[min((t + b) // 2, h - 1)][x][k] - bg[k]) for k in range(3)) > 60]
        report["paintedWidthPx"] = painted and painted[-1] - painted[0] + 1
        print(json.dumps(report))
        problems = []
        if add["class"] != "android.widget.Button" or add["rid"]:
            problems.append(f"Add Machine is not a native Button ({add['class']} {add['rid']})")
        if (r - l) < 0.6 * w:
            problems.append(f"EdgeButton {r - l} px wide, under 60 % of {w}")
        if (b - t) < 55 * density:
            problems.append(f"EdgeButton {b - t} px high, under 55 dp")
        if b < 0.85 * h:
            problems.append(f"EdgeButton ends at {b}, above the bottom 15 % of {h}")
        if not painted or painted[-1] - painted[0] + 1 < 0.4 * (r - l):
            problems.append("EdgeButton not painted")
        if problems:
            fail("; ".join(problems))
    else:
        fail("unknown check " + kind)


if __name__ == "__main__":
    main()
