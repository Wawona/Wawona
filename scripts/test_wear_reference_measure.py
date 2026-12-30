#!/usr/bin/env python3
"""Unit tests for wear_reference_measure.py against hand-written dumps and PNGs."""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from test_wear_list_measure import png  # noqa: E402

PKG = "com.wawona.wearreference"


def dump(tags):
    nodes = "".join(
        f'<node class="{cls}" package="{PKG}" resource-id="{tag}" clickable="{str(click).lower()}" '
        f'content-desc="" text="{text}" bounds="[{l},{t}][{r},{b}]"/>'
        for tag, cls, click, text, (l, t, r, b) in tags)
    return (f'<?xml version="1.0"?><hierarchy><node package="{PKG}" class="android.widget.FrameLayout" '
            f'bounds="[0,0][60,60]">{nodes}</node></hierarchy>')


BG, FILL = (16, 16, 20), (60, 64, 90)


class ReferenceMeasureTest(unittest.TestCase):
    def run_measure(self, initial, scrolled, png0, png1, *flags):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "size").write_text("Physical size: 60x60\n")
            (d / "dens").write_text("Physical density: 320\n")
            (d / "0.xml").write_text(dump(initial))
            (d / "1.xml").write_text(dump(scrolled))
            (d / "0.png").write_bytes(png0)
            (d / "1.png").write_bytes(png1)
            p = subprocess.run([sys.executable, str(HERE / "wear_reference_measure.py"), *flags,
                                *(str(d / n) for n in ("size", "dens", "0.xml", "0.png", "1.xml", "1.png"))],
                               capture_output=True, text=True)
            return p.returncode, json.loads(p.stdout), p.stderr

    def test_title_buttons_rows_and_scroll(self):
        initial = [("ref-title", "android.view.View", False, "Machines", (20, 2, 40, 8)),
                   ("ref-row-a", "android.widget.Button", True, "A", (4, 10, 56, 22)),
                   ("ref-row-b", "android.widget.Button", True, "B", (4, 24, 56, 36)),
                   ("ref-add", "android.widget.Button", True, "", (16, 50, 44, 60))]
        scrolled = [("ref-row-a", "android.widget.Button", True, "A", (4, 0, 56, 6)),
                    ("ref-row-b", "android.widget.Button", True, "B", (4, 8, 56, 20)),
                    ("ref-add", "android.widget.Button", True, "", (16, 50, 44, 60))]
        p0 = png(60, 60, BG, [((4, 10, 56, 22), FILL), ((4, 24, 56, 36), FILL)])
        p1 = png(60, 60, BG, [((10, 0, 50, 5), FILL), ((4, 8, 56, 20), FILL)])
        rc, out, err = self.run_measure(initial, scrolled, p0, p1)
        self.assertEqual(rc, 0, err)
        self.assertEqual(out["initial"]["rootBounds"], [0, 0, 60, 60])
        self.assertEqual(out["initial"]["placement"]["ref-title"]["centerXFraction"], 0.5)
        self.assertEqual(out["initial"]["placement"]["ref-add"]["bottomFraction"], 1.0)
        self.assertIsNone(out["initial"]["placement"]["ref-search"])
        rows = out["scrolled"]["rows"]["rows"]
        self.assertEqual([(r["label"], r["paintedWidthPx"], r["fullyVisible"]) for r in rows],
                         [("a", 40, False), ("b", 52, True)])
        self.assertEqual(out["scroll"]["maxRowMovePx"], 16)

    def test_missing_title_or_no_scroll_fails(self):
        rows = [("ref-row-a", "android.widget.Button", True, "A", (4, 10, 56, 22)),
                ("ref-add", "android.widget.Button", True, "", (16, 50, 44, 60))]
        p = png(60, 60, BG, [((4, 10, 56, 22), FILL)])
        rc, _, err = self.run_measure(rows, rows, p, p)
        self.assertEqual(rc, 1)
        self.assertIn("ref-title missing", err)
        self.assertIn("did not scroll", err)

    def test_edge_button_required_at_end_only_with_flag(self):
        title = ("ref-title", "android.view.View", False, "Machines", (20, 2, 40, 8))
        a0 = ("ref-row-a", "android.widget.Button", True, "A", (4, 10, 56, 22))
        a1 = ("ref-row-a", "android.widget.Button", True, "A", (4, 0, 56, 12))
        add = ("ref-add", "android.widget.Button", True, "", (16, 50, 44, 60))
        p0 = png(60, 60, BG, [((4, 10, 56, 22), FILL)])
        p1 = png(60, 60, BG, [((4, 0, 56, 12), FILL)])
        rc, out, err = self.run_measure([title, a0], [a1], p0, p1)
        self.assertEqual(rc, 0, err)
        self.assertEqual(out["edgeButtonVisible"], {"initial": False, "second": False})
        rc, _, err = self.run_measure([title, a0], [a1], p0, p1, "--edge-at-end")
        self.assertEqual(rc, 1)
        self.assertIn("ref-add missing at the end", err)
        rc, out, err = self.run_measure([title, a0], [a1, add], p0, p1, "--edge-at-end")
        self.assertEqual(rc, 0, err)
        self.assertEqual(out["scrolled"]["placement"]["ref-add"]["bottomFraction"], 1.0)


if __name__ == "__main__":
    unittest.main()
