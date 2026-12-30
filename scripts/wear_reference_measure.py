#!/usr/bin/env python3
"""Measure the stock Wear OS reference app (docs/wearos-reference) from real dumps.

Usage:
  wear_reference_measure.py WM_SIZE_TXT WM_DENSITY_TXT INITIAL_XML INITIAL_PNG SCROLLED_XML SCROLLED_PNG

Nodes are found by their Compose test tags (exported as resource ids):
ref-title, ref-search, ref-settings, ref-add and ref-row-<id>. Prints one JSON
document. Exits non-zero when the title or the rows are missing, when the list
did not move, or (--edge-at-end) when ref-add is absent from the second dump. Row widths come from the screenshots, because the
stock SurfaceTransformation scales a row inside its accessibility bounds.
"""
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import wear_list_measure as m  # noqa: E402

PKG = "com.wawona.wearreference"
BUTTONS = ("ref-title", "ref-search", "ref-settings", "ref-add")
MIN_SCROLL_PX = 8


def nodes(path):
    out = {}
    root = None
    for n in ET.parse(path).iter("node"):
        if n.get("package") != PKG:
            continue
        b = list(map(int, re.findall(r"-?\d+", n.get("bounds", ""))))
        if len(b) != 4:
            continue
        if root is None:
            root = b
        rid = n.get("resource-id", "")
        tag = rid.split(":id/", 1)[-1]
        if tag.startswith("ref-") and tag not in out:
            out[tag] = {"bounds": b, "class": n.get("class", ""), "clickable": n.get("clickable") == "true",
                        "label": n.get("content-desc", "") or n.get("text", "")}
    return root, out


def phase(xml, png, w, h, scale):
    root, found = nodes(xml)
    rows = [{"label": tag[len("ref-row-"):], "bounds": v["bounds"]} for tag, v in found.items()
            if tag.startswith("ref-row-") and v["bounds"][3] > v["bounds"][1]]
    rows.sort(key=lambda r: r["bounds"][1])
    summary = m.summarize(rows, w, h, scale, m.painted_widths(png, rows) if rows else {})
    def place(tag):
        v = found.get(tag)
        if v is None:
            return None
        l, t, r, b = v["bounds"]
        return {"bounds": v["bounds"], "centerXFraction": round((l + r) / 2 / w, 4),
                "topFraction": round(t / h, 4), "bottomFraction": round(b / h, 4),
                "widthDp": round((r - l) / scale, 1), "heightDp": round((b - t) / scale, 1),
                "clickable": v["clickable"], "class": v["class"], "label": v["label"]}
    return {"rootBounds": root, "rows": summary, "placement": {t: place(t) for t in BUTTONS}}


def main(argv):
    # Stock ScreenScaffold keeps the EdgeButton below an overflowing list and
    # reveals it at the end, so --edge-at-end requires it in the second phase.
    edge_at_end = "--edge-at-end" in argv
    argv = [a for a in argv if a != "--edge-at-end"]
    if len(argv) != 7:
        raise SystemExit(__doc__)
    size_txt, dens_txt, x0, p0, x1, p1 = argv[1:]
    w, h, scale = m.screen(open(size_txt).read(), open(dens_txt).read())
    first, second = phase(x0, p0, w, h, scale), phase(x1, p1, w, h, scale)
    out = {"screenPx": [w, h], "densityScale": scale, "initial": first, "scrolled": second}
    before = [{"label": r["label"], "bounds": r["bounds"]} for r in first["rows"]["rows"]]
    after = [{"label": r["label"], "bounds": r["bounds"]} for r in second["rows"]["rows"]]
    out["scroll"] = m.scroll_delta(before, after)
    out["edgeButtonVisible"] = {"initial": first["placement"]["ref-add"] is not None,
                                "second": second["placement"]["ref-add"] is not None}
    print(json.dumps(out, indent=2))
    problems = []
    if first["rootBounds"] is None:
        problems.append("no app root")
    if first["placement"]["ref-title"] is None:
        problems.append("ref-title missing initially")
    if edge_at_end and second["placement"]["ref-add"] is None:
        problems.append("ref-add missing at the end of the list")
    if not before:
        problems.append("no machine rows initially")
    if out["scroll"]["maxRowMovePx"] < MIN_SCROLL_PX and not out["scroll"]["rowsEntered"]:
        problems.append("list did not scroll")
    if problems:
        print("WEAR_REFERENCE_FAILURE " + "; ".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
