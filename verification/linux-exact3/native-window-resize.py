#!/usr/bin/python3
"""Observe native Weston window pixels and exercise real desktop-shell resize.

No application test hooks or forced minimum sizes. The screenshot is measured
before and after actual compositor Super+right-button resize. Fail closed on
ambiguous geometry or if the expected native width was not achieved.
"""
import collections
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time


def pixels(path):
    data = subprocess.check_output(["convert", str(path), "-depth", "8", "ppm:-"])
    match = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\s", data)
    if not match:
        raise RuntimeError("unexpected uncompressed PPM frame")
    width, height = [int(v) for v in match.groups()]
    raw = data[match.end():]
    if len(raw) != width * height * 3:
        raise RuntimeError("bad PPM frame length")
    return width, height, raw


def locate(path, expected):
    width, height, raw = pixels(path)
    groups = collections.defaultdict(list)
    # Weston default wallpaper is patterned; a real GTK surface has long,
    # repeated flat rows near its full width. Require measured exact support
    # on multiple rows, not a guessed fixed position.
    for y in range(40, height):
        row = raw[y * width * 3:(y + 1) * width * 3]
        start = 0
        for x in range(1, width + 1):
            if x != width and row[x * 3:x * 3 + 3] == row[start * 3:start * 3 + 3]:
                continue
            length = x - start
            if abs(length - expected) <= 12 and start > 0 and x < width:
                groups[(round(start / 4) * 4, round(x / 4) * 4)].append((start, x, y))
            start = x
    ranked = sorted(groups.values(), key=len, reverse=True)
    if not ranked or len(ranked[0]) < 6:
        raise RuntimeError(f"cannot measure actual GTK window width {expected}")
    best = ranked[0]
    left = round(sum(a for a,b,y in best)/len(best))
    right = round(sum(b for a,b,y in best)/len(best))
    top = min(y for a,b,y in best)
    return {"left": left, "right": right, "width": right-left,
            "top": top, "screenWidth": width, "screenHeight": height,
            "supportingRows": len(best)}


def shot(path):
    subprocess.run(["import", "-window", "root", str(path)], check=True)


def mouse(*args):
    subprocess.run(["xdotool", *map(str,args)], check=True)


if __name__ == "__main__":
    out, profile, outer, target = Path(sys.argv[1]), sys.argv[2], sys.argv[3], int(sys.argv[4])
    first = out / "product-default-window.png"
    shot(first)
    before = locate(first, 540)
    # Weston default desktop-shell binding modifier Super + right-button
    # resizes the selected surface. Use actual right-middle geometry.
    start_x = before["right"] - 30
    start_y = before["top"] + 200
    dx = target - before["width"]
    if dx:
        mouse("windowfocus", outer)
        if start_x + dx >= before["screenWidth"] - 10:
            # Use the real Weston move binding to make room for expansion.
            mouse("mousemove", before["left"]+150, before["top"]+80, "keydown", "Super_L", "mousedown", 1, "sleep", .2, "mousemove", 180, before["top"]+80, "sleep", .2, "mouseup", 1, "keyup", "Super_L")
            time.sleep(.5)
            shot(out / "product-moved-window.png")
            before = locate(out / "product-moved-window.png", 540)
            start_x = before["right"] - 30
            start_y = before["top"] + 200
            dx = target - before["width"]
        mouse("mousemove", start_x, start_y, "keydown", "Super_L", "mousedown", 3, "sleep", .2, "mousemove", start_x+dx, start_y, "sleep", .3, "mouseup", 3, "keyup", "Super_L")
        time.sleep(1)
    final = out / "product-first-frame.png"
    shot(final)
    after = locate(final, target)
    if abs(after["width"] - target) > 8:
        raise RuntimeError(f"native window width mismatch: {after}")
    (out / "native-window-geometry.json").write_text(json.dumps({"profile":profile,"method":"Weston desktop-shell Super+right-button real resize","before":before,"after":after},indent=2)+"\n")
