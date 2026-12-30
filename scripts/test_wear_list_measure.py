#!/usr/bin/env python3
"""Unit tests for wear_list_measure.py against hand-written uiautomator dumps."""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
PKG = "com.example.wear"


def dump(rows):
    nodes = "".join(
        f'<node class="android.widget.Button" package="{PKG}" clickable="true" enabled="true" '
        f'content-desc="{label}" text="" bounds="[{l},{t}][{r},{b}]"/>'
        for label, (l, t, r, b) in rows
    )
    return f'<?xml version="1.0"?><hierarchy rotation="0"><node package="{PKG}" bounds="[0,0][454,454]">{nodes}</node></hierarchy>'


class MeasureTest(unittest.TestCase):
    def run_measure(self, before, after):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "size").write_text("Physical size: 454x454\n")
            (d / "dens").write_text("Physical density: 320\n")
            (d / "b.xml").write_text(dump(before))
            (d / "a.xml").write_text(dump(after))
            p = subprocess.run([sys.executable, str(HERE / "wear_list_measure.py"), PKG,
                                str(d / "size"), str(d / "dens"), str(d / "b.xml"), str(d / "a.xml")],
                               capture_output=True, text=True)
            return p.returncode, (json.loads(p.stdout) if p.stdout.strip() else None), p.stderr

    def test_real_scroll_is_measured(self):
        before = [("desk, Stopped", (60, 120, 394, 200)), ("lab, Stopped", (40, 210, 414, 290)),
                  ("laptop, Stopped", (60, 300, 394, 380)), ("mini, Stopped", (90, 390, 364, 470))]
        after = [("lab, Stopped", (60, 100, 394, 180)), ("laptop, Stopped", (40, 190, 414, 270)),
                 ("mini, Stopped", (60, 280, 394, 360))]
        rc, out, _ = self.run_measure(before, after)
        self.assertEqual(rc, 0)
        self.assertEqual(out["before"]["visibleRowCount"], 4)
        self.assertEqual(out["before"]["fullyVisibleRowCount"], 3)
        self.assertEqual(out["before"]["firstVisibleRow"]["topPx"], 120)
        self.assertEqual(out["before"]["firstVisibleRow"]["topDp"], 60.0)
        self.assertEqual(out["before"]["rows"][1]["widthPx"], 374)
        self.assertEqual(out["scroll"]["maxRowMovePx"], 110)
        self.assertEqual(out["scroll"]["rowsLeft"], ["desk, Stopped"])

    def test_static_list_fails(self):
        rows = [("desk, Stopped", (60, 120, 394, 200))]
        rc, _, err = self.run_measure(rows, rows)
        self.assertEqual(rc, 1)
        self.assertIn("did not scroll", err)

    def test_missing_list_fails(self):
        rc, _, err = self.run_measure([], [("desk, Stopped", (60, 120, 394, 200))])
        self.assertNotEqual(rc, 0)
        self.assertIn("no native machine rows", err)

    def test_duplicate_list_fails(self):
        rows = [("desk, Stopped", (60, 120, 394, 200)), ("desk, Stopped", (60, 220, 394, 300))]
        rc, _, err = self.run_measure(rows, rows)
        self.assertNotEqual(rc, 0)
        self.assertIn("duplicate", err)


if __name__ == "__main__":
    unittest.main()
