"""Verify the retained build, installation, native interactions and edge scans."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parent

def require(condition, reason):
    if not condition:
        raise SystemExit(reason)

def hashes(path):
    result = {}
    for line in path.read_text().splitlines():
        digest, name = line.split("  ", 1)
        require(name not in result, name)
        result[name] = digest
    return result

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

files = hashes(root / "SHA256SUMS")
require(files == {"./" + str(p.relative_to(root)): digest(p)
                  for p in root.rglob("*") if p.is_file() and p != root / "SHA256SUMS"},
        "Missing, unexpected or modified evidence")
for run, product, framework in [
    ("19", "6caee71affec5232713b92a1da746ff2ee3f9957", "fc12580ad6be80e9e0771163817dad00bdb507eb"),
    ("20", "e361a7bd72e6d2d774758700ba860fa4d1d67a33", "1278d0a33df3a42dbea18320eef5ac9f7b8a78a2"),
    ("21", "63199487298d00e0546c8f569a9866e56fddd6f7", "0ba47de3134276db04cb8f7cbd953a2221a040b3"),
]:
    build = root / ("light" + run)
    receipt = build / "Wawona.app.astra-receipt"
    meta = dict(line.split("=", 1) for line in receipt.read_text().splitlines()[:8])
    require(meta["product"] == product and
            meta["framework"] == framework, "Source mismatch")
    require((build / "command.txt").read_text().strip() == "cargo xtask build ios exit 0", "Build")
    art = hashes(build / "artifacts.sha256")
    require(art[receipt.name] == digest(receipt), "Receipt")
    for key, name in [("executable", "Wawona.app/Wawona"), ("libwawona", "libwawona.a"),
                      ("link_map", "link.map"), ("backend", "common.json")]:
        require(meta[key + "_sha256"] == art[name], name)
    installed = hashes(build / f"edges{run}-installed.sha256")
    for name in ("Wawona", "Info.plist", "app.ibc"):
        require(installed[name] == art["Wawona.app/" + name], name)
    if run == "20":
        require(installed == hashes(root / "pad27-installed20.sha256"), "iPad installation differs")
for device in ("pad17", "pad18", "pad27"):
    require(installed == hashes(root / f"{device}-installed21.sha256"), device)
if len(sys.argv) > 1:
    for name, value in installed.items():
        require(digest(Path(sys.argv[1]) / name) == value, name)

def check(folder, suite, actions):
    log = (folder / "tests.log").read_text()
    require((folder / "exit").read_text().strip() == "0" and
            suite + " testLibrary]' passed" in log and "failed" not in log, folder)
    for action in actions:
        require('Tap "' + action + '"' in log, action)
    return log

if sys.platform == "darwin":
    temp = tempfile.TemporaryDirectory()
    ink = Path(temp.name) / "title"
    subprocess.run(["xcrun", "swiftc", root / "title.swift", "-o", ink], check=True)
    tool = Path(temp.name) / "scan"
    subprocess.run(["xcrun", "swiftc", root / "measure9.swift", "-o", tool], check=True)
for theme, color in [("light19", "f2f2f7"), ("dark19", "000000"),
                     ("light20", "f2f2f7"), ("dark20", "000000"),
                     ("light21", "f2f2f7"), ("dark21", "000000")]:
    folder = root / theme
    log = check(folder, "Adaptive013", ["tab-settings", "tab-machines", "BackButton",
                                         "tab-search", "Close", "wwn.machines.row.north"])
    require("scroll frames (62.0, 132.0, 302.0, 206.0) (364.0, 78.0, 448.0, 260.0) bar (0.0, 338.0" in log, theme)
    for key in ("switch-multipleClients", "settings-section-dependencies"):
        require("edge " + key in log, key)
    for state in ("display", "scrolled", "north-selected"):
        scan = (folder / (state + ".scan")).read_text()
        require("x 2520\n0..<1206 " + color in scan, state)
        if sys.platform == "darwin":
            observed = subprocess.check_output([tool,
                                                 folder / (state + ".png")], text=True)
            require(observed == scan, "Image scan mismatch " + state)
check(root / "modern-sidebar19", "Sidebar013", ["settings-search", "settings-section-bridge",
                                                "Close", "tab-machines"])
bridge = (root / "modern-sidebar19/bridge-closed.ax.txt").read_text()
require("StaticText, {{396.0, 303.3}, {118.0, 22.0}}, label: 'Control Socket'" in bridge and
        "TextField, {{526.0, 303.3}, {254.0, 22.0}}" in bridge, "Bridge socket alignment")
for run in ("19", "20", "21"):
    folder = root / ("pad27-native" + run)
    check(folder, "Sidebar013", ["settings-search", "settings-section-bridge", "Clear text",
                                 "settings-section-display", "tab-machines"])
    if sys.platform == "darwin":
        for state in ("catalog", "selected", "return"):
            expected = "missing" if run == "19" and state != "return" else "visible"
            subprocess.run([ink, folder / (state + ".png"), expected], check=True)
for device in ("pad17", "pad18"):
    folder = root / f"{device}-cancel21"
    log = check(folder, "Sidebar013", ["settings-search", "settings-section-bridge", "Cancel",
                                       "settings-section-display", "tab-machines"])
    require("primary (0.0, 24.0, 312.0, 50.0) cancel (239.0, 33.0, 53.0, 30.0)" in log, "Cancel frame")
print(len(files), "files verified")
