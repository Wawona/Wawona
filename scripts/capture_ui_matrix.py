#!/usr/bin/env python3
"""Automated multi-platform UI screenshot & UX audit capture for Wawona.

Captures comparable screens across:
  - web_mobile (390x844 via headless Chromium CDP)
  - web_desktop (1440x900 via headless Chromium CDP)
  - android (phone via Google apksim ctl)
  - macos (signed Wawona.app via APFS clone + ExactStartURL + screencapture)
  - ios (iPhone Simulator via xcrun simctl + agent-device)
  - ipados (iPad Simulator via xcrun simctl + agent-device)

Outputs PNGs, manifest.json (with accessibility/console/network findings),
and an index.html contact sheet for harsh side-by-side UI/UX grading.

Zero third-party Python packages required (stdlib only).
"""

from __future__ import annotations

import argparse
import base64
import datetime as dt
import functools
import glob
import hashlib
import html
import http.server
import json
import os
import re
import shutil
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path
from typing import Any, Optional

DEFAULT_WEB_DIR = "/tmp/exact3-wawona-web-v9"
DEFAULT_ANDROID_APK = "/tmp/exact3-wawona-android-v9/app.apk"
DEFAULT_MACOS_APP = "/tmp/exact3-wawona-macos-v9/Wawona.app"
DEFAULT_FALLBACK_MACOS_APP = "/tmp/exact3-wawona-macos-unified/Wawona.app"
DEFAULT_IOS_UDID = "D349760C-F216-4EED-BAA7-29A62CC48777"
DEFAULT_IPAD_UDID = "C41C9FC7-A68B-4371-BE72-2E404A2674EC"
DEFAULT_BUNDLE_ID = "com.aspauldingcode.wawona.exact"
DEFAULT_ANDROID_BIN = "/Users/8amps/.local/bin/android"
DEFAULT_BUN_BIN = "/Users/8amps/.bun/bin/bun"
DEFAULT_AGENT_DEVICE_MJS = "/Users/8amps/Wawona/agent-device/bin/agent-device.mjs"

SCREENS = [
    "machines",
    "detail",
    "edit",
    "settings",
    "settings_display",
    "settings_input",
    "settings_tags",
]

MACOS_ROUTES = {
    "machines": "/",
    "detail": "/remote/apple-container",
    "edit": "/m/apple-container",
    "settings": "/settings",
    "settings_display": "/settings/display",
    "settings_input": "/settings/input",
    "settings_tags": "/settings/tags",
}


def find_chromium() -> Optional[str]:
    candidates = sorted(
        glob.glob("/Users/8amps/Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-mac-arm64/chrome-headless-shell")
        + glob.glob("/Users/8amps/Library/Caches/ms-playwright/chromium-*/chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing"),
        reverse=True,
    )
    for c in candidates:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return shutil.which("chromium") or shutil.which("google-chrome")


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def log(msg: str) -> None:
    print(f"[capture] {msg}", flush=True)


def run(cmd: list[str], *, env: Optional[dict[str, str]] = None, timeout: int = 30, check: bool = False) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=timeout, check=check)


def png_size(path: Path) -> Optional[list[int]]:
    try:
        data = path.read_bytes()
        if data[:8] == b"\x89PNG\r\n\x1a\n" and len(data) >= 24:
            w, h = struct.unpack(">II", data[16:24])
            return [int(w), int(h)]
    except Exception:
        pass
    return None


# ---------------------------------------------------------------------------
# Minimal stdlib WebSocket + Chrome DevTools Protocol client
# ---------------------------------------------------------------------------

class MiniCDP:
    def __init__(self, ws_url: str, timeout: float = 15.0) -> None:
        m = re.match(r"ws://([^:/]+):(\d+)(/.*)", ws_url)
        if not m:
            raise ValueError(f"Unsupported ws URL: {ws_url}")
        host, port, path = m.group(1), int(m.group(2)), m.group(3)
        self.sock = socket.create_connection((host, port), timeout=timeout)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        req = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {host}:{port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode("ascii"))
        buf = b""
        while b"\r\n\r\n" not in buf:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise ConnectionError("CDP handshake failed")
            buf += chunk
        header, rest = buf.split(b"\r\n\r\n", 1)
        if b"101" not in header.splitlines()[0]:
            raise ConnectionError(f"CDP bad upgrade response: {header!r}")
        self._buf = bytearray(rest)
        self._next_id = 1
        self.console_errors: list[str] = []
        self.http_errors: list[str] = []

    def close(self) -> None:
        try:
            self.sock.close()
        except Exception:
            pass

    def _read_exact(self, n: int) -> bytes:
        while len(self._buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise ConnectionError("CDP socket closed")
            self._buf.extend(chunk)
        out = bytes(self._buf[:n])
        del self._buf[:n]
        return out

    def _recv_frame(self) -> tuple[int, bytes]:
        b0, b1 = self._read_exact(2)
        opcode = b0 & 0x0F
        masked = (b1 & 0x80) != 0
        length = b1 & 0x7F
        if length == 126:
            length = struct.unpack(">H", self._read_exact(2))[0]
        elif length == 127:
            length = struct.unpack(">Q", self._read_exact(8))[0]
        mask = self._read_exact(4) if masked else b""
        payload = bytearray(self._read_exact(length))
        if masked:
            for i in range(length):
                payload[i] ^= mask[i & 3]
        return opcode, bytes(payload)

    def _send_text(self, text: str) -> None:
        data = text.encode("utf-8")
        mask = os.urandom(4)
        header = bytearray([0x81])
        n = len(data)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126)
            header.extend(struct.pack(">H", n))
        else:
            header.append(0x80 | 127)
            header.extend(struct.pack(">Q", n))
        header.extend(mask)
        masked = bytes(b ^ mask[i & 3] for i, b in enumerate(data))
        self.sock.sendall(bytes(header) + masked)

    def call(self, method: str, params: Optional[dict[str, Any]] = None) -> dict[str, Any]:
        cid = self._next_id
        self._next_id += 1
        msg: dict[str, Any] = {"id": cid, "method": method}
        if params:
            msg["params"] = params
        self._send_text(json.dumps(msg))
        while True:
            opcode, payload = self._recv_frame()
            if opcode == 0x8:
                raise ConnectionError("CDP closed by peer")
            if opcode == 0x9:
                # ping -> pong
                self.sock.sendall(b"\x8A\x80" + os.urandom(4))
                continue
            if opcode != 0x1:
                continue
            obj = json.loads(payload.decode("utf-8"))
            if "method" in obj:
                ev = obj["method"]
                p = obj.get("params") or {}
                if ev == "Runtime.exceptionThrown":
                    desc = p.get("exceptionDetails", {}).get("text", "exception")
                    self.console_errors.append(str(desc))
                elif ev == "Runtime.consoleAPICalled" and p.get("type") == "error":
                    args = [str(a.get("value") or a.get("description") or "") for a in p.get("args", [])]
                    self.console_errors.append(" ".join(args).strip())
                elif ev == "Network.responseReceived":
                    status = p.get("response", {}).get("status", 0)
                    url = p.get("response", {}).get("url", "")
                    if status >= 400:
                        self.http_errors.append(f"{status} {url}")
                continue
            if obj.get("id") == cid:
                if "error" in obj:
                    raise RuntimeError(f"CDP {method} error: {obj['error']}")
                return obj.get("result") or {}

    def eval(self, expr: str) -> Any:
        res = self.call("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
        return res.get("result", {}).get("value")

    def screenshot(self, out_path: Path) -> None:
        res = self.call("Page.captureScreenshot", {"format": "png"})
        out_path.write_bytes(base64.b64decode(res["data"]))


class _SPAHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format: str, *args: Any) -> None:
        pass

    def do_GET(self) -> None:
        clean = self.path.split("?", 1)[0]
        path = self.translate_path(clean)
        if os.path.isdir(path) and not clean.endswith("/"):
            self.path = "/index.html"
        elif not os.path.exists(path) and "." not in os.path.basename(clean):
            self.path = "/index.html"
        super().do_GET()


def start_spa_server(root: str) -> tuple[socketserver.TCPServer, int]:
    port = free_port()
    handler = functools.partial(_SPAHandler, directory=root)
    socketserver.TCPServer.allow_reuse_address = True
    httpd = socketserver.TCPServer(("127.0.0.1", port), handler)
    t = threading.Thread(target=httpd.serve_forever, daemon=True)
    t.start()
    return httpd, port


def capture_web(web_dir: str, out_dir: Path, profile: str, width: int, height: int, scale: int) -> dict[str, Any]:
    plat_dir = out_dir / profile
    plat_dir.mkdir(parents=True, exist_ok=True)
    chrome = find_chromium()
    record: dict[str, Any] = {
        "platform": profile,
        "build_source": f"exact3-static-web ({web_dir})",
        "viewport": f"{width}x{height}@{scale}x",
        "screens": {},
        "errors": [],
    }
    if not chrome or not os.path.isdir(web_dir):
        record["errors"].append(f"missing chrome={chrome} or web_dir={web_dir}")
        return record

    httpd, http_port = start_spa_server(web_dir)
    cdp_port = free_port()
    user_data = tempfile.mkdtemp(prefix=f"wawona-cdp-{profile}-")
    proc = subprocess.Popen(
        [
            chrome,
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--disable-dev-shm-usage",
            f"--remote-debugging-port={cdp_port}",
            f"--user-data-dir={user_data}",
            f"--window-size={width},{height}",
            "about:blank",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    cdp: Optional[MiniCDP] = None
    try:
        ws_url = None
        for _ in range(50):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json/list", timeout=1) as resp:
                    targets = json.loads(resp.read().decode("utf-8"))
                    page = next((t for t in targets if t.get("type") == "page"), None)
                    if page and page.get("webSocketDebuggerUrl"):
                        ws_url = page["webSocketDebuggerUrl"]
                        break
            except Exception:
                time.sleep(0.15)
        if not ws_url:
            raise RuntimeError("Could not connect to headless Chromium CDP endpoint")

        cdp = MiniCDP(ws_url)
        cdp.call("Page.enable")
        cdp.call("Runtime.enable")
        cdp.call("Network.enable")
        cdp.call(
            "Emulation.setDeviceMetricsOverride",
            {"width": width, "height": height, "deviceScaleFactor": scale, "mobile": width < 700},
        )

        def wait_idle(sec: float = 0.65) -> None:
            time.sleep(sec)

        def click_js(selector_js: str, label: str) -> bool:
            js = f"""
            (() => {{
              const el = {selector_js};
              if (!el) return false;
              el.click();
              return true;
            }})()
            """
            ok = bool(cdp.eval(js))
            if not ok:
                record["errors"].append(f"web click miss: {label}")
            wait_idle(0.6)
            return ok

        def audit_dom() -> dict[str, Any]:
            return cdp.eval("""
            (() => {
              const btns = [...document.querySelectorAll('button')].filter(b => b.offsetParent !== null);
              const unnamed = btns.filter(b => !(b.getAttribute('aria-label') || b.innerText.trim() || b.getAttribute('title'))).length;
              const overflow = document.documentElement.scrollWidth > window.innerWidth + 1;
              const hasFixture = document.body.innerText.includes('Overflow 1');
              const h1 = document.querySelector('h1, [role="heading"][aria-level="1"]');
              const h1Rect = h1 ? h1.getBoundingClientRect() : null;
              return {
                url: location.pathname,
                buttons: btns.length,
                unnamedButtons: unnamed,
                horizontalOverflow: overflow,
                hasFixture,
                h1Text: h1 ? h1.innerText.trim() : "",
                h1Left: h1Rect ? Math.round(h1Rect.left) : null,
              };
            })()
            """) or {}

        def snap(name: str) -> None:
            p = plat_dir / f"{name}.png"
            cdp.screenshot(p)
            dom = audit_dom()
            record["screens"][name] = {"file": str(p), "size": png_size(p), "dom": dom}
            log(f"{profile}/{name}: {p.name} {png_size(p)} h1={dom.get('h1Text')!r} unnamed={dom.get('unnamedButtons')}")

        # 1. Machines
        cdp.call("Page.navigate", {"url": f"http://127.0.0.1:{http_port}/"})
        wait_idle(1.2)
        snap("machines")

        # 2. Detail (Apple Container)
        if width < 700:
            click_js("document.querySelector('[data-testid=\"wwn.machines.row.apple-container\"]')", "row apple-container")
        else:
            # On wide, Apple Container may already be selected or clickable in sidebar
            click_js("document.querySelector('[data-testid=\"wwn.machines.row.apple-container\"]') || [...document.querySelectorAll('button, [role=\"button\"], [role=\"treeitem\"]')].find(e => e.innerText.includes('Apple Container'))", "wide apple-container")
        snap("detail")

        # 3. Edit Machine
        click_js("document.querySelector('[data-testid=\"inspector-edit\"]') || [...document.querySelectorAll('button')].find(b => b.innerText.trim() === 'Edit')", "edit button")
        snap("edit")

        # Return to Machines then open Settings
        click_js("document.querySelector('[data-testid=\"editor-cancel\"]') || [...document.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Cancel')", "editor cancel")
        if width < 700:
            click_js("document.querySelector('[data-testid=\"detail-back\"]') || [...document.querySelectorAll('button')].find(b => b.getAttribute('aria-label')?.includes('Back'))", "detail back")
        click_js("document.querySelector('[data-testid=\"machine-settings\"]') || [...document.querySelectorAll('button')].find(b => (b.getAttribute('aria-label') || '').includes('Settings'))", "settings gear")
        snap("settings")

        # 4. Settings -> Display
        click_js("document.querySelector('[data-testid=\"settings-section-display\"]')", "settings display")
        snap("settings_display")

        # 5. Settings -> Input
        if width < 700:
            click_js("document.querySelector('[data-testid=\"settings-section-back\"]')", "back to settings")
        click_js("document.querySelector('[data-testid=\"settings-section-input\"]')", "settings input")
        snap("settings_input")

        # 6. Settings -> Tags
        if width < 700:
            click_js("document.querySelector('[data-testid=\"settings-section-back\"]')", "back to settings")
        click_js("document.querySelector('[data-testid=\"settings-section-tags\"]')", "settings tags")
        snap("settings_tags")

        record["console_errors"] = cdp.console_errors
        record["http_errors"] = cdp.http_errors
    finally:
        if cdp:
            cdp.close()
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
        httpd.shutdown()
        shutil.rmtree(user_data, ignore_errors=True)
    return record


# ---------------------------------------------------------------------------
# Android via Google apksim ctl
# ---------------------------------------------------------------------------

def _android_ctl(android_bin: str, instance: str, *args: str, binary: bool = False) -> bytes | str:
    env = os.environ.copy()
    env["ANDROID_CLI_APKSIM"] = "1"
    p = subprocess.run([android_bin, "apksim", "--", "ctl", instance, *args], env=env, capture_output=True, timeout=25)
    if p.returncode != 0:
        raise RuntimeError(f"apksim ctl {args} failed ({p.returncode}): {p.stderr.decode('utf-8', 'replace')[:300]}")
    return p.stdout if binary else p.stdout.decode("utf-8", "replace")


def _dump_android_nodes(android_bin: str, instance: str) -> list[dict[str, Any]]:
    raw = _android_ctl(android_bin, instance, "dump-views")
    data = json.loads(raw)
    nodes: list[dict[str, Any]] = []

    def walk(n: dict[str, Any]) -> None:
        if n:
            nodes.append(n)
            for c in n.get("children") or []:
                walk(c)

    for w in data.get("windows") or []:
        walk(w.get("root") or {})
    return nodes


def _center(bounds: list[int]) -> tuple[int, int]:
    return ((bounds[0] + bounds[2]) // 2, (bounds[1] + bounds[3]) // 2)


def _find_node(nodes: list[dict[str, Any]], *, text_eq: Optional[str] = None, text_has: Optional[str] = None, clickable_only: bool = False, cls_has: Optional[str] = None) -> Optional[dict[str, Any]]:
    for n in nodes:
        if clickable_only and not n.get("clickable"):
            continue
        if cls_has and cls_has not in str(n.get("class") or ""):
            continue
        t = str(n.get("text") or "")
        d = str(n.get("contentDescription") or "")
        if text_eq is not None and (t == text_eq or d == text_eq):
            return n
        if text_has is not None and (text_has in t or text_has in d):
            return n
    return None


def capture_android(apk: str, out_dir: Path, instance: str, android_bin: str) -> dict[str, Any]:
    plat_dir = out_dir / "android"
    plat_dir.mkdir(parents=True, exist_ok=True)
    record: dict[str, Any] = {
        "platform": "android",
        "build_source": f"exact3-apk ({apk})",
        "viewport": "1080x2400 (phone)",
        "screens": {},
        "errors": [],
    }
    if not os.path.isfile(apk) or not os.path.isfile(android_bin):
        record["errors"].append(f"missing apk={apk} or android_bin={android_bin}")
        return record

    env = os.environ.copy()
    env["ANDROID_CLI_APKSIM"] = "1"
    # Always start a clean isolated headless instance so coordinates & state are deterministic.
    inst = f"{instance}-matrix"
    proc = subprocess.Popen(
        [android_bin, "apksim", "--", apk, "--profile", "phone", "--headless", "--audio", "null", "--fresh", "--instance", inst],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        # Wait until dump-views succeeds and shows Machines
        nodes: list[dict[str, Any]] = []
        for _ in range(40):
            try:
                nodes = _dump_android_nodes(android_bin, inst)
                if _find_node(nodes, text_eq="Machines"):
                    break
            except Exception:
                pass
            time.sleep(0.5)
        time.sleep(1.0)

        def snap(name: str) -> list[dict[str, Any]]:
            raw_png = _android_ctl(android_bin, inst, "screenshot", binary=True)
            p = plat_dir / f"{name}.png"
            p.write_bytes(raw_png)
            cur = _dump_android_nodes(android_bin, inst)
            unnamed = sum(
                1 for n in cur
                if n.get("clickable") and "Button" in str(n.get("class") or "")
                and not (n.get("text") or n.get("contentDescription"))
            )
            has_fixture = any("Overflow 1" in str(n.get("text") or "") for n in cur)
            record["screens"][name] = {
                "file": str(p),
                "size": png_size(p),
                "a11y": {"unnamedButtons": unnamed, "hasFixture": has_fixture},
            }
            log(f"android/{name}: {p.name} {png_size(p)} unnamedButtons={unnamed}")
            return cur

        def tap(node: Optional[dict[str, Any]], label: str, wait: float = 0.85) -> bool:
            if not node or not node.get("bounds"):
                record["errors"].append(f"android tap miss: {label}")
                return False
            x, y = _center(node["bounds"])
            _android_ctl(android_bin, inst, "input", "tap", str(x), str(y))
            time.sleep(wait)
            return True

        # 1. Machines
        nodes = snap("machines")
        # Save header icon buttons before navigating away
        header_btns = sorted(
            [n for n in nodes if n.get("clickable") and "Button" in str(n.get("class") or "") and n.get("bounds", [0, 9999])[1] < 200],
            key=lambda n: n["bounds"][0],
        )

        # 2. Detail (Apple Container)
        tap(_find_node(nodes, text_has="Apple Container", clickable_only=True), "Apple Container row")
        nodes = snap("detail")

        # 3. Edit Machine
        tap(_find_node(nodes, text_eq="Edit", clickable_only=True) or _find_node(nodes, text_has="Edit"), "Edit button")
        nodes = snap("edit")

        # Back to Machines: tap top-left Cancel button (bounds[1] < 200, x < 250)
        cancel_btn = _find_node(nodes, text_eq="Cancel", clickable_only=True)
        if not cancel_btn:
            top_left = sorted(
                [n for n in nodes if n.get("clickable") and n.get("bounds", [9999, 9999])[1] < 200 and n.get("bounds", [9999, 0])[0] < 250],
                key=lambda n: n["bounds"][0],
            )
            cancel_btn = top_left[0] if top_left else None
        tap(cancel_btn, "Edit Cancel")
        nodes = _dump_android_nodes(android_bin, inst)
        back_btn = _find_node(nodes, text_eq="Machines", clickable_only=True) or _find_node(nodes, text_has="Machines", clickable_only=True)
        tap(back_btn, "Detail back")
        nodes = _dump_android_nodes(android_bin, inst)

        # Re-read header gear button on Machines
        header_btns = sorted(
            [n for n in nodes if n.get("clickable") and "Button" in str(n.get("class") or "") and n.get("bounds", [0, 9999])[1] < 200],
            key=lambda n: n["bounds"][0],
        )
        gear_btn = _find_node(nodes, text_has="Settings", clickable_only=True) or (header_btns[0] if header_btns else None)
        tap(gear_btn, "Settings gear")
        nodes = _dump_android_nodes(android_bin, inst)

        # Exact 3 Android Settings may land on Display first or Catalog first
        if _find_node(nodes, text_eq="Display") and not _find_node(nodes, text_eq="Dependencies"):
            snap("settings_display")
            tap(_find_node(nodes, text_eq="Settings", clickable_only=True) or _find_node(nodes, text_has="Settings"), "Back to Settings catalog")
            nodes = snap("settings")
        else:
            nodes = snap("settings")
            tap(_find_node(nodes, text_eq="Display", clickable_only=True), "Display row")
            nodes = snap("settings_display")
            tap(_find_node(nodes, text_eq="Settings", clickable_only=True), "Back to Settings catalog")
            nodes = _dump_android_nodes(android_bin, inst)

        # Input
        tap(_find_node(nodes, text_eq="Input", clickable_only=True), "Input row")
        nodes = snap("settings_input")
        tap(_find_node(nodes, text_eq="Settings", clickable_only=True), "Back to Settings catalog")
        nodes = _dump_android_nodes(android_bin, inst)

        # Tags
        tap(_find_node(nodes, text_eq="Tags", clickable_only=True), "Tags row")
        snap("settings_tags")
    except Exception as e:
        record["errors"].append(str(e))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
    return record


# ---------------------------------------------------------------------------
# macOS via APFS clone + ExactStartURL + screencapture
# ---------------------------------------------------------------------------

def _find_macos_window_id(owner: str = "Wawona") -> Optional[int]:
    owner_lit = json.dumps(owner)
    swift_code = f"""
import CoreGraphics
import Foundation
let target = {owner_lit}
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
var best: (Int, Double) = (0, 0)
for w in list {{
    if (w["kCGWindowOwnerName"] as? String) == target,
       let num = (w["kCGWindowNumber"] as? NSNumber)?.intValue,
       let b = w["kCGWindowBounds"] as? [String: Any] {{
        let width = (b["Width"] as? NSNumber)?.doubleValue ?? 0
        let height = (b["Height"] as? NSNumber)?.doubleValue ?? 0
        if width > 200, height > 200, (width * height) > best.1 {{
            best = (num, width * height)
        }}
    }}
}}
if best.0 > 0 {{
    print(best.0)
}}
"""
    p = run(["swift", "-e", swift_code], timeout=20)
    txt = p.stdout.strip()
    return int(txt) if txt.isdigit() else None


def capture_macos(app_path: str, out_dir: Path) -> dict[str, Any]:
    plat_dir = out_dir / "macos"
    plat_dir.mkdir(parents=True, exist_ok=True)
    if not os.path.isdir(app_path) and os.path.isdir(DEFAULT_FALLBACK_MACOS_APP):
        app_path = DEFAULT_FALLBACK_MACOS_APP
    record: dict[str, Any] = {
        "platform": "macos",
        "build_source": f"exact3-macos-app ({app_path})",
        "viewport": "1100x760 (native AppKit)",
        "screens": {},
        "errors": [],
    }
    if not os.path.isdir(app_path):
        record["errors"].append(f"missing macOS app: {app_path}")
        return record

    for name, route in MACOS_ROUTES.items():
        tmp_app = Path(f"/tmp/wawona-mac-shot-{name}.app")
        try:
            if tmp_app.exists():
                shutil.rmtree(tmp_app)
            run(["/bin/cp", "-cR", app_path, str(tmp_app)], check=True)
            plist = str(tmp_app / "Contents" / "Info.plist")
            run(["/usr/libexec/PlistBuddy", "-c", f"Set :ExactStartURL {route}", plist], check=True)
            run(["codesign", "--force", "--sign", "-", str(tmp_app)], check=True)
            run(["open", "-n", str(tmp_app)], check=True)
            # Wait for mapped window
            wid = None
            for _ in range(25):
                time.sleep(0.35)
                wid = _find_macos_window_id("Wawona")
                if wid:
                    break
            time.sleep(0.8)
            if not wid:
                record["errors"].append(f"macos/{name}: no onscreen window for route {route}")
                continue
            out_png = plat_dir / f"{name}.png"
            run(["screencapture", "-x", "-l", str(wid), str(out_png)], check=True)
            record["screens"][name] = {"file": str(out_png), "size": png_size(out_png), "route": route, "wid": wid}
            log(f"macos/{name}: {out_png.name} {png_size(out_png)} route={route}")
        except Exception as e:
            record["errors"].append(f"macos/{name}: {e}")
        finally:
            run(["pkill", "-f", f"{tmp_app}/Contents/MacOS/Wawona"])
            time.sleep(0.25)
            shutil.rmtree(tmp_app, ignore_errors=True)
    return record


# ---------------------------------------------------------------------------
# iOS & iPadOS via xcrun simctl (+ agent-device snapshot/press where available)
# ---------------------------------------------------------------------------

def _simctl_shot(udid: str, out_png: Path) -> None:
    run(["xcrun", "simctl", "io", udid, "screenshot", str(out_png)], check=True)


def _agent_device(args: list[str], *, session: str, udid: str, timeout: int = 35) -> subprocess.CompletedProcess:
    env = os.environ.copy()
    env["DEVELOPER_DIR"] = "/Applications/Xcode.app/Contents/Developer"
    return run([DEFAULT_BUN_BIN, DEFAULT_AGENT_DEVICE_MJS, *args, "--session", session, "--udid", udid], env=env, timeout=timeout)


def _parse_ad_ref(snapshot_text: str, patterns: list[str]) -> Optional[str]:
    for pat in patterns:
        rx = re.compile(pat, re.IGNORECASE)
        for line in snapshot_text.splitlines():
            if rx.search(line):
                m = re.search(r"(@e\d+)", line)
                if m:
                    return m.group(1)
    return None


def capture_apple_sim(platform: str, udid: str, out_dir: Path, bundle_id: str) -> dict[str, Any]:
    plat_dir = out_dir / platform
    plat_dir.mkdir(parents=True, exist_ok=True)
    record: dict[str, Any] = {
        "platform": platform,
        "build_source": "exact2-installed-sim-app (Exact 3 iOS sim blocked: module_link=false)",
        "udid": udid,
        "screens": {},
        "errors": [],
    }
    env = os.environ.copy()
    env["DEVELOPER_DIR"] = "/Applications/Xcode.app/Contents/Developer"
    try:
        # Ensure app is installed and launched cleanly
        info = run(["xcrun", "simctl", "listapps", udid], env=env, timeout=20)
        if bundle_id not in info.stdout:
            record["errors"].append(f"{platform}: {bundle_id} not installed on {udid}")
            return record
        run(["xcrun", "simctl", "terminate", udid, bundle_id], env=env)
        time.sleep(0.4)
        run(["xcrun", "simctl", "launch", udid, bundle_id], env=env, check=True)
        time.sleep(2.2)

        def snap(name: str) -> None:
            p = plat_dir / f"{name}.png"
            _simctl_shot(udid, p)
            record["screens"][name] = {"file": str(p), "size": png_size(p)}
            log(f"{platform}/{name}: {p.name} {png_size(p)}")

        # Always capture the real launch screen immediately
        snap("machines")

        # Try agent-device semantic navigation for additional screens
        session = f"wawona-matrix-{platform}"
        if os.path.isfile(DEFAULT_BUN_BIN) and os.path.isfile(DEFAULT_AGENT_DEVICE_MJS):
            try:
                _agent_device(["open", bundle_id], session=session, udid=udid, timeout=30)
                time.sleep(1.0)
                snap_res = _agent_device(["snapshot"], session=session, udid=udid, timeout=30)
                tree = snap_res.stdout
                if snap_res.returncode == 0 and "@e" in tree:
                    # Try Detail (Apple Container)
                    ac = _parse_ad_ref(tree, [r"Apple Container"])
                    if ac:
                        _agent_device(["press", ac], session=session, udid=udid)
                        time.sleep(0.9)
                        snap("detail")
                        ed = _parse_ad_ref(_agent_device(["snapshot"], session=session, udid=udid).stdout, [r"\bEdit\b"])
                        if ed:
                            _agent_device(["press", ed], session=session, udid=udid)
                            time.sleep(0.9)
                            snap("edit")
                            _agent_device(["back"], session=session, udid=udid)
                            time.sleep(0.5)
                        if platform == "ios":
                            _agent_device(["back"], session=session, udid=udid)
                            time.sleep(0.5)
                    # Try Settings gear
                    tree = _agent_device(["snapshot"], session=session, udid=udid).stdout
                    gear = _parse_ad_ref(tree, [r"Settings", r"gear", r"machine-settings"])
                    if gear:
                        _agent_device(["press", gear], session=session, udid=udid)
                        time.sleep(0.9)
                        snap("settings")
                        stree = _agent_device(["snapshot"], session=session, udid=udid).stdout
                        for sec_key, sec_label in [("settings_display", r"\bDisplay\b"), ("settings_input", r"\bInput\b"), ("settings_tags", r"\bTags\b")]:
                            ref = _parse_ad_ref(stree, [sec_label])
                            if ref:
                                _agent_device(["press", ref], session=session, udid=udid)
                                time.sleep(0.8)
                                snap(sec_key)
                                if platform == "ios":
                                    _agent_device(["back"], session=session, udid=udid)
                                    time.sleep(0.5)
                                    stree = _agent_device(["snapshot"], session=session, udid=udid).stdout
                else:
                    record["errors"].append(f"{platform}: agent-device snapshot unavailable (rc={snap_res.returncode}); captured launch screen only")
            except Exception as e:
                record["errors"].append(f"{platform}: agent-device nav failed: {e}")
    except Exception as e:
        record["errors"].append(f"{platform}: {e}")
    return record


# ---------------------------------------------------------------------------
# Contact sheet HTML generator
# ---------------------------------------------------------------------------

def write_contact_sheet(out_dir: Path, manifest: dict[str, Any]) -> Path:
    platforms = list(manifest["platforms"].keys())
    rows_html = []
    for scr in SCREENS:
        cells = []
        for plat in platforms:
            info = manifest["platforms"][plat].get("screens", {}).get(scr)
            if info and os.path.isfile(info["file"]):
                rel = os.path.relpath(info["file"], out_dir)
                size = info.get("size") or []
                dim = f"{size[0]}x{size[1]}" if len(size) == 2 else ""
                cells.append(
                    f'<td class="cell"><a href="{html.escape(rel)}" target="_blank">'
                    f'<img src="{html.escape(rel)}" alt="{html.escape(plat)} {html.escape(scr)}" loading="lazy">'
                    f'</a><div class="meta">{html.escape(dim)}</div></td>'
                )
            else:
                cells.append('<td class="cell missing">not captured</td>')
        rows_html.append(f"<tr><th>{html.escape(scr)}</th>{''.join(cells)}</tr>")

    header_cells = "".join(
        f'<th>{html.escape(p)}<div class="src">{html.escape(manifest["platforms"][p].get("build_source",""))}</div></th>'
        for p in platforms
    )
    doc = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Wawona UI Matrix - {html.escape(manifest["generated_at"])}</title>
<style>
  body {{ background: #111317; color: #e8eaed; font-family: -apple-system, BlinkMacSystemFont, sans-serif; margin: 24px; }}
  h1 {{ font-size: 20px; margin: 0 0 8px; }}
  p.sub {{ color: #9aa0a6; font-size: 13px; margin: 0 0 18px; }}
  table {{ border-collapse: collapse; width: 100%; }}
  th, td {{ border: 1px solid #2b2f36; padding: 8px; vertical-align: top; text-align: left; }}
  th {{ background: #1b1e24; font-size: 12px; position: sticky; top: 0; }}
  th .src {{ color: #8b949e; font-weight: 400; font-size: 10px; margin-top: 2px; word-break: break-word; max-width: 240px; }}
  td.cell img {{ max-width: 240px; max-height: 440px; width: auto; height: auto; border-radius: 6px; display: block; background: #000; }}
  td.cell .meta {{ color: #8b949e; font-size: 10px; margin-top: 4px; }}
  td.missing {{ color: #6e7681; font-size: 11px; text-align: center; vertical-align: middle; min-width: 120px; }}
</style>
</head>
<body>
<h1>Wawona Multi-Platform UI Capture Matrix</h1>
<p class="sub">Generated {html.escape(manifest["generated_at"])} · Platforms: {html.escape(", ".join(platforms))}</p>
<table>
<thead><tr><th>Screen</th>{header_cells}</tr></thead>
<tbody>{''.join(rows_html)}</tbody>
</table>
</body>
</html>
"""
    path = out_dir / "index.html"
    path.write_text(doc, encoding="utf-8")
    return path


def main() -> int:
    ap = argparse.ArgumentParser(description="Capture Wawona UI matrix across web, android, macos, ios, ipados.")
    ap.add_argument("--platforms", default="web_mobile,web_desktop,android,macos,ios,ipados")
    ap.add_argument("--out", default="")
    ap.add_argument("--web-dir", default=DEFAULT_WEB_DIR)
    ap.add_argument("--android-apk", default=DEFAULT_ANDROID_APK)
    ap.add_argument("--macos-app", default=DEFAULT_MACOS_APP)
    ap.add_argument("--ios-udid", default=DEFAULT_IOS_UDID)
    ap.add_argument("--ipad-udid", default=DEFAULT_IPAD_UDID)
    ap.add_argument("--bundle-id", default=DEFAULT_BUNDLE_ID)
    args = ap.parse_args()

    ts = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    out_dir = Path(args.out) if args.out else Path(f"/tmp/wawona-ui-matrix-{ts}")
    out_dir.mkdir(parents=True, exist_ok=True)
    requested = [p.strip() for p in args.platforms.split(",") if p.strip()]

    manifest: dict[str, Any] = {
        "generated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        "out_dir": str(out_dir),
        "platforms": {},
    }

    for p in requested:
        log(f"=== {p} ===")
        if p == "web_mobile":
            manifest["platforms"][p] = capture_web(args.web_dir, out_dir, "web_mobile", 390, 844, 2)
        elif p == "web_desktop":
            manifest["platforms"][p] = capture_web(args.web_dir, out_dir, "web_desktop", 1440, 900, 1)
        elif p == "android":
            manifest["platforms"][p] = capture_android(args.android_apk, out_dir, "wawona", DEFAULT_ANDROID_BIN)
        elif p == "macos":
            manifest["platforms"][p] = capture_macos(args.macos_app, out_dir)
        elif p == "ios":
            manifest["platforms"][p] = capture_apple_sim("ios", args.ios_udid, out_dir, args.bundle_id)
        elif p == "ipados":
            manifest["platforms"][p] = capture_apple_sim("ipados", args.ipad_udid, out_dir, args.bundle_id)
        else:
            log(f"unknown platform: {p}")

    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    sheet = write_contact_sheet(out_dir, manifest)
    log(f"DONE: {sheet}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
