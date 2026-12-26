#!/usr/bin/python3
"""Actual native GTK AT-SPI and keyboard proof inside the private Weston lane.

Record the actual accessible tree and real actions; no simulated DOM, OCR-only
assertion, profile persistence write, or remote connection.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import sys
import time

import pyatspi

OUT = Path(sys.argv[1])
MODE = sys.argv[2]
OUT.mkdir(parents=True, exist_ok=True)
RECEIPT = {"mode": MODE, "steps": []}


def describe(obj):
    state = obj.getState()
    return {
        "name": obj.name or "",
        "role": obj.getRoleName(),
        "description": obj.description or "",
        "visible": state.contains(pyatspi.STATE_VISIBLE),
        "showing": state.contains(pyatspi.STATE_SHOWING),
        "enabled": state.contains(pyatspi.STATE_ENABLED),
    }


def walk_once():
    root = pyatspi.Registry.getDesktop(0)
    stack = [root]
    found = []
    stale = False
    while stack and len(found) < 3000:
        obj = stack.pop()
        if obj is None:
            stale = True
            continue
        try:
            record = describe(obj)
            found.append((obj, record))
            for index in reversed(range(min(obj.childCount, 1000))):
                try:
                    child = obj.getChildAtIndex(index)
                    if child is None:
                        stale = True
                    else:
                        stack.append(child)
                except (RuntimeError, GLibError):
                    stale = True
        except (RuntimeError, GLibError):
            stale = True
    return found, stale


def walk():
    # GTK route replacement can retire a child after childCount but before
    # getChildAtIndex. Re-observe boundedly; never fabricate missing controls
    # or repeat an already-delivered native click.
    last = []
    for attempt in range(3):
        last, stale = walk_once()
        if not stale:
            return last
        RECEIPT["staleObservationRetries"] = RECEIPT.get("staleObservationRetries", 0) + 1
        time.sleep(0.05 * (attempt + 1))
    return last


# GI calls can fail during actual route destruction. Re-observe the next
# scene rather than holding a stale accessible pointer.
try:
    from gi.repository import GLib
    GLibError = GLib.Error
except ImportError:
    GLibError = RuntimeError


def visible(record):
    return record["visible"] and record["showing"]


def wait(predicate, label, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        nodes = walk()
        for obj, record in nodes:
            if visible(record) and predicate(record):
                return obj, record
        time.sleep(0.2)
    capture("failure-" + label)
    raise RuntimeError(f"actual visible accessible control missing: {label}")


def snapshot(name):
    observed = walk()
    _, records = zip(*observed) if observed else ((), ())
    (OUT / (name + "-atspi.json")).write_text(json.dumps(list(records), indent=2) + "\n")


def capture(name):
    snapshot(name)
    subprocess.run(["import", "-window", "root", str(OUT / (name + ".png"))], check=True)


def click(predicate, label):
    obj, record = wait(predicate, label)
    action = obj.queryAction()
    names = [action.getName(i) for i in range(action.nActions)]
    if not names:
        raise RuntimeError(f"{label} exposes no genuine native action")
    index = next((i for i, name in enumerate(names) if name.lower() in ("click", "activate", "press")), 0)
    if not action.doAction(index):
        raise RuntimeError(f"{label} native action refused")
    RECEIPT["steps"].append({"action": "AT-SPI", "control": record, "actualAction": names[index]})


def keyboard(*args):
    # The actual nested Weston window is observed via XQueryTree/xwininfo,
    # not guessed from an EWMH name (no X11 window manager on this runner).
    outer = sys.argv[3]
    subprocess.run(["xdotool", "windowfocus", outer], check=True)
    focus = subprocess.check_output(["xdotool", "getwindowfocus"], text=True).strip()
    if int(focus, 0) != int(outer, 0):
        raise RuntimeError(f"native outer X focus {focus} != {outer}")
    subprocess.run(["xdotool", *args], check=True)
    RECEIPT["steps"].append({"action": "X11 nested Weston native keyboard", "outerWindow": outer, "arguments": list(args)})


def editable_text(obj):
    # GTK 4.14.5 editable GetText clamps end to [0,len], so -1
    # unconditionally returns empty. Query the actual CharacterCount first.
    def read(candidate):
        text = candidate.queryText()
        count = text.characterCount
        value = text.getText(0, count)
        if len(value) != count:
            raise RuntimeError("native text count mismatch")
        return value
    try:
        return read(obj)
    except (NotImplementedError, RuntimeError, GLibError):
        for index in range(obj.childCount):
            try:
                child = obj.getChildAtIndex(index)
                if child is not None:
                    return read(child)
            except (NotImplementedError, RuntimeError, GLibError):
                pass
        raise RuntimeError("native search exposes no actual text interface")


def surface_origin(frame, bounds):
    # The width scan detects a flat full-width body row, not necessarily
    # GTK's titlebar origin. The actual titlebar is flat across an interior
    # strip; the Weston background is patterned. Confirm four contiguous
    # rows, rather than adding an assumed decoration height.
    import runpy
    pixels = runpy.run_path(str(Path(__file__).with_name("native-window-resize.py")))["pixels"]
    width, height, raw = pixels(frame)
    x, y = bounds["left"], bounds["top"]
    if width != bounds["screenWidth"] or height != bounds["screenHeight"]:
        raise RuntimeError("native focus frame geometry changed")
    flat = set()
    for row in range(max(40, y-85), min(height, y+8)):
        sample = raw[(row*width+x+24)*3:(row*width+x+144)*3]
        if len(sample) == 360 and all(max(sample[c::3])-min(sample[c::3]) <= 2 for c in range(3)):
            flat.add(row)
    candidates = [row for row in flat if all(row+i in flat for i in range(4))]
    if not candidates:
        raise RuntimeError("cannot observe actual GTK titlebar origin")
    return min(candidates)


def wait_search_value(expected):
    deadline = time.monotonic() + 5
    value = None
    while time.monotonic() < deadline:
        search, _ = wait(name("Search machines"), "search-value")
        value = editable_text(search)
        if value == expected:
            return value
        time.sleep(0.1)
    raise RuntimeError(f"actual native search value {value!r}, expected {expected!r}")


def name(expected):
    return lambda record: record["name"] == expected


def button(predicate):
    return lambda r: r["role"] in ("push button", "toggle button", "button") and predicate(r)


def focus_search(search):
    # First use the actual AT-SPI focus API. Some GTK SearchEntry delegate
    # objects expose text but refuse grabFocus; then send real pointer input,
    # derived from the measured actual native window and accessible bounds.
    try:
        if search.queryComponent().grabFocus():
            RECEIPT["steps"].append({"action": "native AT-SPI focus"})
            return
    except (RuntimeError, GLibError, NotImplementedError) as error:
        RECEIPT["steps"].append({"state": "AT-SPI focus refused", "reason": str(error)})
    bounds = json.loads((OUT / "native-window-geometry.json").read_text())["after"]
    frame = OUT / "product-search-focus-observation.png"
    subprocess.run(["import", "-window", "root", str(frame)], check=True)
    origin = surface_origin(frame, bounds)
    rect = search.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
    rx, ry, rw, rh = rect.x, rect.y, rect.width, rect.height
    if not (0 <= rx < bounds["width"] and 0 <= ry < 250 and rw > 40 and rh > 10):
        raise RuntimeError("actual native search extents invalid")
    x = bounds["left"] + rx + min(rw // 2, 80)
    y = origin + ry + rh // 2
    keyboard("mousemove", str(x), str(y), "click", "1")
    RECEIPT["steps"].append({"action": "native pointer focus", "method": "measured GTK titlebar origin + actual AT-SPI WINDOW extents",
        "position": [x,y], "observedFrameOrigin": origin, "widthScanTop": bounds["top"], "localBounds": [rx,ry,rw,rh]})

def product():
    compact = MODE.startswith("product-compact")
    wait(button(name("Add Machine")), "native-toolbar-add")
    wait(button(name("Settings")), "native-toolbar-settings")
    wait(name("Search machines"), "native-search")
    capture("product-machines")
    # Run native transport-independent route actions before the separate
    # physical keyboard test. No profile or preference mutation is saved.
    click(button(name("Add Machine")), "native-toolbar-add-action")
    wait(name("Machine name"), "add-machine-name")
    capture("product-add")
    click(button(name("Cancel")), "add-cancel")
    wait(name("Search machines"), "library-after-add")
    click(button(lambda r: r["name"].startswith("Desktop Linux,")), "desktop-linux-row")
    if compact:
        _, chosen = wait(name("Desktop Linux"), "compact-detail-heading")
        wait(button(lambda r: r["name"] in ("Edit machine", "Edit", "Edit…")), "compact-detail-edit")
        if any(visible(r) and r["name"].startswith("Desktop Linux,") and "Current item" in r["description"] for _, r in walk()):
            raise RuntimeError("compact presentation unexpectedly retained the wide sidebar")
    else:
        _, chosen = wait(lambda r: r["name"].startswith("Desktop Linux,") and "Current item" in r["description"], "desktop-linux-current")
    RECEIPT["steps"].append({"state": "actual selected machine", "presentation": "compact-detail" if compact else "wide-sidebar", "control": chosen})
    capture("product-desktop-linux")
    click(button(lambda r: r["name"] in ("Edit machine", "Edit", "Edit…")), "edit-machine")
    wait(name("Machine name"), "edit-machine-name")
    capture("product-edit")
    click(button(name("Cancel")), "edit-cancel")
    if compact and not any(visible(r) and r["name"] == "Search machines" for _, r in walk()):
        click(button(lambda r: r["name"] in ("Back to Machines", "Machines", "Back")), "detail-back")
    wait(name("Search machines"), "library-after-edit")
    click(button(name("Settings")), "native-toolbar-settings-action")
    _, display = wait(button(name("Display")), "settings-catalog")
    RECEIPT["steps"].append({"state": "actual Settings catalog", "control": display})
    capture("product-settings")
    click(button(name("Display")), "settings-display")
    wait(lambda r: "Force Server-Side Decorations" in r["name"], "display-decorations")
    capture("product-display")
    if compact:
        click(button(lambda r: r["name"] in ("Back to Settings", "Settings", "Back")), "settings-back")
    click(button(lambda r: r["name"] in ("Done", "Close Settings")), "settings-close")
    wait(name("Search machines"), "library-after-settings")
    # Genuine physical keyboard input through the observed nested native XID.
    search, _ = wait(name("Search machines"), "search-focus")
    focus_search(search)
    time.sleep(0.2)
    keyboard("key", "ctrl+a")
    keyboard("type", "--delay", "35", "Travel laptop")
    wait(button(lambda r: r["name"].startswith("Travel laptop,")), "search-result")
    text = wait_search_value("Travel laptop")
    if any(visible(r) and r["name"].startswith("Desktop Linux,") for _, r in walk()):
        raise RuntimeError("nonmatching Desktop Linux remains visible in native search")
    RECEIPT["steps"].append({"state": "actual GTK search text", "value": text})
    capture("product-search")
    keyboard("key", "ctrl+a", "BackSpace")
    wait(button(lambda r: r["name"].startswith("Desktop Linux,")), "search-restored")
    wait_search_value("")
    RECEIPT["steps"].append({"state": "actual GTK search cleared", "value": ""})
    capture("product-search-cleared")

def fixture():
    app_pid = int(sys.argv[3])
    def children():
        result = subprocess.run(["ps", "-o", "comm=", "--ppid", str(app_pid)], text=True, capture_output=True)
        return [line.strip() for line in result.stdout.splitlines()]
    _, status = wait(name("Local CPU client preview · input not connected"), "actual-local-shm-preview", 30)
    if not any("gtk4-demo" in name for name in children()):
        raise RuntimeError("actual stock GTK demo child missing after frame")
    runtime_dirs = list(Path(tempfile.gettempdir()).glob(f"wwn-{app_pid}-*"))
    if not runtime_dirs:
        raise RuntimeError("actual app-private compositor directory missing")
    RECEIPT["steps"].append({"state": "actual generated GtkPicture provider frame delivered", "control": status, "child": "gtk4-demo", "privateSessionCount": len(runtime_dirs)})
    capture("local-gtk-client-fixture")
    click(name("Stop preview"), "stop-local-client")
    wait(name("Preview stopped"), "fixture-stopped")
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and (any("gtk4-demo" in name for name in children()) or any(p.exists() for p in runtime_dirs)):
        time.sleep(0.1)
    if any("gtk4-demo" in name for name in children()) or any(p.exists() for p in runtime_dirs):
        raise RuntimeError("native provider failed to clean actual child or isolated runtime after removal")
    RECEIPT["steps"].append({"state": "actual child and isolated runtime reclaimed after native view removal"})
    capture("local-gtk-client-stopped")


try:
    (fixture if MODE == "fixture" else product)()
    RECEIPT["passed"] = True
except Exception as error:
    RECEIPT["error"] = str(error)
    try:
        capture(MODE + "-failure")
    except Exception as capture_error:
        RECEIPT["captureError"] = str(capture_error)
    raise
finally:
    (OUT / (MODE + "-interaction.json")).write_text(json.dumps(RECEIPT, indent=2) + "\n")
