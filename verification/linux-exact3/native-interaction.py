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


def walk():
    root = pyatspi.Registry.getDesktop(0)
    stack = [root]
    found = []
    while stack and len(found) < 3000:
        obj = stack.pop()
        try:
            record = describe(obj)
            found.append((obj, record))
            for index in reversed(range(min(obj.childCount, 1000))):
                try:
                    stack.append(obj.getChildAtIndex(index))
                except (RuntimeError, GLibError):
                    pass
        except (RuntimeError, GLibError):
            pass
    return found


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
    snapshot("failure-" + label)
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
    subprocess.run(["xdotool", *args], check=True)
    RECEIPT["steps"].append({"action": "X11 nested Weston native keyboard", "arguments": list(args)})


def editable_text(obj):
    try:
        return obj.queryText().getText(0, -1)
    except (NotImplementedError, RuntimeError, GLibError):
        for index in range(obj.childCount):
            try:
                child = obj.getChildAtIndex(index)
                return child.queryText().getText(0, -1)
            except (NotImplementedError, RuntimeError, GLibError):
                pass
        raise RuntimeError("native search exposes no actual text interface")


def name(expected):
    return lambda record: record["name"] == expected


def product():
    # A real stock titlebar maximize button grows the native product to the
    # wide layout. If already wide, do not impose a second window transition.
    wait(lambda r: r["name"] in ("Settings", "Search machines", "Add Machine"), "product-launch")
    maximize = [(o, r) for o, r in walk() if visible(r) and r["name"].lower() == "maximize"]
    if maximize:
        click(lambda r: r["name"].lower() == "maximize", "maximize")
        time.sleep(1)
    wait(name("Search machines"), "native-search")
    wait(name("Add Machine"), "native-toolbar-add")
    wait(name("Settings"), "native-toolbar-settings")
    capture("product-machines")
    # Select the actual machine profile by the native row action. Verify
    # current item description, rather than confusing it with selection.
    click(lambda r: r["name"].startswith("Desktop Linux,"), "desktop-linux-row")
    _, chosen = wait(lambda r: r["name"].startswith("Desktop Linux,") and "Current item" in r["description"], "desktop-linux-current")
    RECEIPT["steps"].append({"state": "actual current machine", "control": chosen})
    capture("product-desktop-linux")
    search, record = wait(name("Search machines"), "search-focus")
    if not search.queryComponent().grabFocus():
        raise RuntimeError("native search refused focus")
    time.sleep(0.2)
    keyboard("key", "ctrl+a")
    keyboard("type", "--delay", "35", "Travel laptop")
    wait(lambda r: r["name"].startswith("Travel laptop,"), "search-result")
    search, record = wait(name("Search machines"), "search-value")
    text = editable_text(search)
    if text != "Travel laptop":
        raise RuntimeError(f"actual native search value {text!r}")
    if any(visible(r) and r["name"].startswith("Desktop Linux,") for _, r in walk()):
        raise RuntimeError("nonmatching Desktop Linux remains visible in native search")
    RECEIPT["steps"].append({"state": "actual GTK search text", "value": text})
    capture("product-search")
    keyboard("key", "ctrl+a", "BackSpace")
    wait(lambda r: r["name"].startswith("Desktop Linux,"), "search-restored")
    search, _ = wait(name("Search machines"), "search-cleared")
    if editable_text(search) != "":
        raise RuntimeError("native search did not clear")
    click(name("Settings"), "native-toolbar-settings-action")
    _, display = wait(lambda r: r["name"] in ("Display", "Graphics", "Environment"), "settings-catalog")
    RECEIPT["steps"].append({"state": "actual Settings catalog", "control": display})
    capture("product-settings")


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
    (product if MODE == "product" else fixture)()
    RECEIPT["passed"] = True
finally:
    (OUT / (MODE + "-interaction.json")).write_text(json.dumps(RECEIPT, indent=2) + "\n")
