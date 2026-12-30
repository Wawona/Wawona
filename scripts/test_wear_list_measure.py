#!/usr/bin/env python3
"""Unit tests for wear_list_measure.py against hand-written uiautomator dumps."""
import json
import pathlib
import subprocess
import sys
import tempfile
import struct
import unittest
import zlib

HERE = pathlib.Path(__file__).resolve().parent
PKG = "com.example.wear"


def dump(rows, root=None):
    nodes = "".join(
        f'<node class="android.widget.Button" package="{PKG}" clickable="true" enabled="true" '
        f'content-desc="{label}" text="" bounds="[{l},{t}][{r},{b}]"/>'
        for label, (l, t, r, b) in rows
    )
    rid = "" if root is None else f' resource-id="{PKG}:id/wawona-root"'
    rb = "[0,0][454,454]" if root is None else f"[{root[0]},{root[1]}][{root[2]},{root[3]}]"
    return f'<?xml version="1.0"?><hierarchy rotation="0"><node package="{PKG}"{rid} bounds="{rb}">{nodes}</node></hierarchy>'


def png(w, h, bg, rects):
    """RGBA PNG with filled rects, cycling filters None/Sub/Up so the decoder sees each."""
    px = [[bg] * w for _ in range(h)]
    for (l, t, r, b), colour in rects:
        for y in range(t, b):
            for x in range(l, r):
                px[y][x] = colour
    raw, prev = b"", bytes(w * 4)
    for y in range(h):
        line = bytes(c for p in px[y] for c in (*p, 255))
        f = y % 3
        if f == 1:
            enc = bytes((line[i] - (line[i - 4] if i >= 4 else 0)) & 255 for i in range(len(line)))
        elif f == 2:
            enc = bytes((line[i] - prev[i]) & 255 for i in range(len(line)))
        else:
            enc = line
        raw += bytes([f]) + enc
        prev = line
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class MeasureTest(unittest.TestCase):
    def run_measure(self, before, after, pngs=None, log=None, root=None, flags=(), raw=None):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "size").write_text("Physical size: 454x454\n")
            (d / "dens").write_text("Physical density: 320\n")
            (d / "b.xml").write_text(raw[0] if raw else dump(before, root))
            (d / "a.xml").write_text(raw[1] if raw else dump(after, root))
            extra = []
            if pngs:
                (d / "b.png").write_bytes(pngs[0])
                (d / "a.png").write_bytes(pngs[1])
                extra = [str(d / "b.png"), str(d / "a.png")]
                if log is not None:
                    (d / "t.log").write_text(log)
                    extra.append(str(d / "t.log"))
            p = subprocess.run([sys.executable, str(HERE / "wear_list_measure.py"), *flags, PKG,
                                str(d / "size"), str(d / "dens"), str(d / "b.xml"), str(d / "a.xml"), *extra],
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


    def test_fitting_list_passes_only_with_allow_fit(self):
        rows = [("desk, Remote", (16, 100, 438, 168)), ("lab, Remote", (16, 168, 438, 236))]
        rc, _, err = self.run_measure(rows, rows)
        self.assertEqual(rc, 1)
        self.assertIn("did not scroll", err)
        rc, out, _ = self.run_measure(rows, rows, flags=["--allow-fit"])
        self.assertEqual(rc, 0)
        self.assertTrue(out["scroll"]["contentFits"])

    def test_allow_fit_still_fails_when_rows_are_cut_off(self):
        rows = [("desk, Remote", (16, 100, 438, 168)), ("lab, Remote", (16, 400, 438, 454))]
        rc, out, err = self.run_measure(rows, rows, flags=["--allow-fit"])
        self.assertEqual(rc, 1)
        self.assertFalse(out["scroll"]["contentFits"])
        self.assertIn("did not scroll", err)

    def test_native_rows_mode_skips_canvas_and_small_buttons(self):
        def xml(top):
            return (f'<?xml version="1.0"?><hierarchy><node package="{PKG}" bounds="[0,0][454,454]">'
                    f'<node class="android.widget.Button" package="{PKG}" clickable="true" content-desc="Back to Settings" '
                    f'resource-id="{PKG}:id/settings-section-back" bounds="[20,{top}][440,{top + 40}]"/>'
                    f'<node class="android.widget.Button" package="{PKG}" clickable="true" content-desc="Icon" bounds="[200,{top}][250,{top + 40}]"/>'
                    f'<node class="android.widget.Button" package="{PKG}" clickable="true" content-desc="Display" bounds="[16,{top + 60}][438,{top + 128}]"/>'
                    f'<node class="android.widget.Button" package="{PKG}" clickable="true" content-desc="Input" bounds="[16,{top + 128}][438,{top + 196}]"/>'
                    '</node></hierarchy>')
        rc, out, _ = self.run_measure([], [], flags=["--rows=native"], raw=(xml(100), xml(40)))
        self.assertEqual(rc, 0)
        self.assertEqual([r["label"] for r in out["before"]["rows"]], ["Display", "Input"])
        self.assertEqual(out["scroll"]["maxRowMovePx"], 60)

    def test_rows_at_screen_edges_are_not_fully_visible(self):
        # uiautomator clips bounds to the screen, so an edge-touching row is partial.
        before = [("top, Remote", (16, 0, 344, 49)), ("mid, Remote", (16, 49, 344, 117)),
                  ("end, Remote", (16, 400, 344, 454))]
        after = [("mid, Remote", (16, 20, 344, 88)), ("end, Remote", (16, 300, 344, 368))]
        rc, out, _ = self.run_measure(before, after)
        self.assertEqual(rc, 0)
        self.assertEqual(out["before"]["visibleRowCount"], 3)
        self.assertEqual(out["before"]["fullyVisibleRowCount"], 1)
        self.assertEqual([r["fullyVisible"] for r in out["before"]["rows"]], [False, True, False])
        self.assertEqual(out["after"]["fullyVisibleRowCount"], 2)

    def test_rows_past_an_inset_root_are_not_fully_visible(self):
        # An inset round root clips rows the screen-edge rule cannot see.
        rows = [("a, Remote", (83, 167, 371, 279)), ("b, Remote", (83, 347, 371, 415))]
        moved = [("a, Remote", (83, 100, 371, 212)), ("b, Remote", (83, 280, 371, 348))]
        rc, out, _ = self.run_measure(rows, moved, root=(67, 67, 387, 387))
        self.assertEqual(rc, 0)
        self.assertEqual([r["fullyVisible"] for r in out["before"]["rows"]], [True, False])
        self.assertEqual(out["after"]["fullyVisibleRowCount"], 2)

    def test_rows_under_a_header_outside_the_scroll_view_are_not_fully_visible(self):
        # Square Settings, run 52683956162: Exact reports a row scrolled under
        # the Canvas header with unclipped bounds [16,69][344,137]; the scroll
        # view holding the rows starts at 136.
        def raw(rows):
            nodes = "".join(
                f'<node class="android.widget.Button" package="{PKG}" clickable="true" enabled="true" '
                f'content-desc="{label}" text="" bounds="[{l},{t}][{r},{b}]"/>' for label, (l, t, r, b) in rows)
            return (f'<?xml version="1.0"?><hierarchy rotation="0"><node package="{PKG}" resource-id="{PKG}:id/wawona-root" '
                    f'bounds="[0,0][454,454]"><node package="{PKG}" class="android.view.ViewGroup" bounds="[0,0][454,136]"/>'
                    f'<node package="{PKG}" class="android.widget.ScrollView" bounds="[0,136][454,454]"/>{nodes}</node></hierarchy>')
        before = [("Display, x", (16, 144, 344, 212)), ("Input, x", (16, 212, 344, 280))]
        after = [("Input, x", (16, 69, 344, 137)), ("Graphics, x", (16, 137, 344, 205))]
        rc, out, err = self.run_measure(before, after, raw=(raw(before), raw(after)))
        self.assertEqual(rc, 0, err)
        self.assertEqual([r["fullyVisible"] for r in out["before"]["rows"]], [True, True])
        self.assertEqual([r["fullyVisible"] for r in out["after"]["rows"]], [False, True])

    def test_painted_widths_and_transform_log(self):
        bg, fill = (240, 240, 250), (200, 205, 250)
        # Equal row bounds; the edge row paints narrower, as the edge transform does.
        before_rows = [("edge, Remote", (4, 0, 44, 12)), ("mid, Remote", (4, 14, 44, 26))]
        after_rows = [("edge, Remote", (4, 10, 44, 22)), ("mid, Remote", (4, 24, 44, 36))]
        before_png = png(48, 60, bg, [((8, 0, 40, 9), fill), ((4, 14, 44, 26), fill)])
        after_png = png(48, 60, bg, [((6, 10, 42, 20), fill), ((4, 24, 44, 36), fill)])
        log = ("12-30 I ExactWearStock: Row transform topPx=-10 bottomPx=12 viewportPx=30 scale=0.8 label=edge, Remote\n"
               "12-30 I ExactWearStock: Row transform topPx=-4 bottomPx=14 viewportPx=30 scale=0.9 label=edge, Remote\n"
               "12-30 I ExactWearStock: Row transform topPx=16 bottomPx=28 viewportPx=30 scale=1.0 label=mid, Remote\n")
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "size").write_text("Physical size: 48x60\n")
            (d / "dens").write_text("Physical density: 320\n")
            (d / "b.xml").write_text(dump(before_rows))
            (d / "a.xml").write_text(dump(after_rows))
            (d / "b.png").write_bytes(before_png)
            (d / "a.png").write_bytes(after_png)
            (d / "t.log").write_text(log)
            p = subprocess.run([sys.executable, str(HERE / "wear_list_measure.py"), PKG, *(str(d / n) for n in
                                ("size", "dens", "b.xml", "a.xml", "b.png", "a.png", "t.log"))],
                               capture_output=True, text=True)
        self.assertEqual(p.returncode, 0, p.stderr)
        out = json.loads(p.stdout)
        widths = {r["label"]: (r["paintedWidthPx"], r["paintedHeightPx"]) for r in out["before"]["rows"]}
        self.assertEqual(widths, {"edge, Remote": (32, 9), "mid, Remote": (40, 12)})
        self.assertEqual(out["after"]["rows"][0]["paintedWidthPx"], 36)
        self.assertEqual(out["rowTransforms"]["edge, Remote"],
                         {"topPx": -4, "bottomPx": 14, "viewportPx": 30, "scale": 0.9})
        self.assertEqual(out["rowTransforms"]["mid, Remote"]["scale"], 1.0)


if __name__ == "__main__":
    unittest.main()
