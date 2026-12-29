#!/usr/bin/env python3
"""Handshake-synchronized real Wayland wl_shm client (stdlib-only).

Connects to the real private Unix domain socket created by canonical Wawona.app,
binds wl_compositor / wl_shm / xdg_wm_base / wl_seat, and coordinates with
WawonaProductUITests via marker files in --sync-dir so each color frame is held
on screen until XCUITest captures and verifies its rendered RGB pixels.
"""
import argparse
import array
import json
import os
import socket
import struct
import stat
import sys
import tempfile
import time


def pad4(n: int) -> int:
    return (n + 3) & ~3


def pack_str(s: str) -> bytes:
    raw = s.encode("utf-8") + b"\x00"
    p = pad4(len(raw))
    return struct.pack("<I", len(raw)) + raw + b"\x00" * (p - len(raw))


def send_msg(sock: socket.socket, obj_id: int, opcode: int, payload: bytes = b"", fds=()):
    size = 8 + len(payload)
    msg = struct.pack("<IHH", obj_id, opcode, size) + payload
    if fds:
        anc = [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", fds).tobytes())]
        sent = sock.sendmsg([msg], anc)
        if sent < len(msg):
            sock.sendall(msg[sent:])
    else:
        sock.sendall(msg)


def recv_msgs(sock: socket.socket, buf: bytearray, timeout: float = 0.1):
    sock.settimeout(timeout)
    try:
        chunk = sock.recv(65536)
        if not chunk:
            return None
        buf.extend(chunk)
    except socket.timeout:
        pass
    msgs = []
    while len(buf) >= 8:
        obj_id, opcode, size = struct.unpack_from("<IHH", buf, 0)
        if size < 8 or size % 4:
            raise ValueError("invalid Wayland frame length")
        if len(buf) < size:
            break
        payload = bytes(buf[8:size])
        del buf[:size]
        msgs.append((obj_id, opcode, payload))
    return msgs


def unpack_str(payload: bytes, offset: int = 0):
    (length,) = struct.unpack_from("<I", payload, offset)
    s = payload[offset + 4 : offset + 4 + length - 1].decode("utf-8", errors="replace")
    return s, offset + 4 + pad4(length)


def write_solid_xrgb(fd: int, width: int, height: int, r: int, g: int, b: int):
    px = bytes([b, g, r, 0xFF])
    row = px * width
    os.lseek(fd, 0, os.SEEK_SET)
    for _ in range(height):
        os.write(fd, row)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--socket", required=True)
    ap.add_argument("--sync-dir", required=True)
    ap.add_argument("--mode", choices=["full", "restart"], default="full")
    ap.add_argument("--width", type=int, default=320)
    ap.add_argument("--height", type=int, default=240)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    if not 1 <= args.width <= 1024 or not 1 <= args.height <= 1024:
        raise ValueError("invalid initial dimensions")
    for directory in (args.sync_dir, os.path.dirname(args.socket)):
        info = os.lstat(directory)
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
            raise ValueError("expected owned private directory: " + directory)
    info = os.lstat(args.socket)
    if not stat.S_ISSOCK(info.st_mode) or info.st_uid != os.getuid():
        raise ValueError("expected owned live socket")
    if os.path.lexists(args.out):
        raise ValueError("receipt already exists")
    receipt = {
        "mode": args.mode,
        "socket": args.socket,
        "globals_count": 0,
        "globals": [],
        "frames_sent": [],
        "buffers_released": [],
        "configures": [],
        "touch_events": [],
        "saw_touch_down": False,
        "saw_touch_motion": False,
        "saw_touch_up": False,
        "saw_host_resize_configure": False,
        "errors": [],
        "started_at": time.time(),
    }

    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(5.0)
    sock.connect(args.socket)
    sock.settimeout(0.1)
    rx = bytearray()
    next_id = 2
    buf_ids = set()

    def alloc_id():
        nonlocal next_id
        oid = next_id
        next_id += 1
        return oid

    def marker_path(name: str) -> str:
        return os.path.join(args.sync_dir, name)

    def write_marker(name: str, text: str = "ok"):
        with open(marker_path(name), "x") as f:
            f.write(text)

    # Registry sync
    reg_id = alloc_id()
    send_msg(sock, 1, 1, struct.pack("<I", reg_id))
    sync_cb = alloc_id()
    send_msg(sock, 1, 0, struct.pack("<I", sync_cb))
    globals_map = {}
    sync_done = False
    deadline = time.monotonic() + 5.0
    while not sync_done and time.monotonic() < deadline:
        msgs = recv_msgs(sock, rx, 0.15)
        if msgs is None:
            receipt["errors"].append("EOF during registry sync")
            break
        for oid, op, p in msgs:
            if oid == 1 and op == 0:
                eo, ec = struct.unpack_from("<II", p, 0)
                m, _ = unpack_str(p, 8)
                receipt["errors"].append(f"wl_display.error obj={eo} code={ec}: {m}")
            elif oid == reg_id and op == 0:
                (name,) = struct.unpack_from("<I", p, 0)
                iface, off = unpack_str(p, 4)
                (ver,) = struct.unpack_from("<I", p, off)
                globals_map[iface] = (name, ver)
                receipt["globals"].append({"name": name, "interface": iface, "version": ver})
            elif oid == sync_cb and op == 0:
                sync_done = True
    if not sync_done or receipt["errors"]:
        raise RuntimeError("registry synchronization failed: " + str(receipt["errors"]))
    receipt["globals_count"] = len(receipt["globals"])

    def bind(iface: str, max_ver: int):
        if iface not in globals_map:
            raise RuntimeError("missing required Wayland global: " + iface)
        name, ver = globals_map[iface]
        oid = alloc_id()
        send_msg(sock, reg_id, 0, struct.pack("<I", name) + pack_str(iface) + struct.pack("<II", min(ver, max_ver), oid))
        return oid

    comp_id = bind("wl_compositor", 4)
    shm_id = bind("wl_shm", 1)
    wm_id = bind("xdg_wm_base", 2)
    seat_id = bind("wl_seat", 5)
    touch_id = None
    if seat_id:
        touch_id = alloc_id()
        send_msg(sock, seat_id, 2, struct.pack("<I", touch_id))

    surf_id = alloc_id()
    send_msg(sock, comp_id, 0, struct.pack("<I", surf_id))
    xdg_surf_id = alloc_id()
    send_msg(sock, wm_id, 2, struct.pack("<II", xdg_surf_id, surf_id))
    toplevel_id = alloc_id()
    send_msg(sock, xdg_surf_id, 1, struct.pack("<I", toplevel_id))
    send_msg(sock, toplevel_id, 2, pack_str("Wawona 037 Handshake"))
    send_msg(sock, surf_id, 6)

    cur_w, cur_h = args.width, args.height
    initial_configured = False
    resize_baseline = None
    accept_touch = False
    touch_active = set()
    touch_moved = set()
    touch_completed = set()
    released = set()

    def pump_once():
        nonlocal cur_w, cur_h, initial_configured
        msgs = recv_msgs(sock, rx, 0.1)
        if msgs is None:
            return False
        for oid, op, p in msgs:
            if oid == 1 and op == 0:
                eo, ec = struct.unpack_from("<II", p, 0)
                m, _ = unpack_str(p, 8)
                receipt["errors"].append(f"wl_display.error obj={eo} code={ec}: {m}")
            elif oid == wm_id and op == 0:
                send_msg(sock, wm_id, 3, p[:4])
            elif oid == xdg_surf_id and op == 0:
                (serial,) = struct.unpack_from("<I", p, 0)
                send_msg(sock, xdg_surf_id, 4, struct.pack("<I", serial))
                initial_configured = True
            elif oid == toplevel_id and op == 0:
                cw, ch = struct.unpack_from("<ii", p, 0)
                receipt["configures"].append({"w": cw, "h": ch, "ts": time.time()})
                if cw > 0 and ch > 0:
                    cur_w, cur_h = cw, ch
                    if resize_baseline is not None and (cw, ch) != resize_baseline:
                        receipt["saw_host_resize_configure"] = True
            elif touch_id and oid == touch_id and accept_touch:
                if op == 0:
                    serial, ts, _s, tid, fx, fy = struct.unpack_from("<IIIIii", p, 0)
                    touch_active.add(tid)
                    receipt["saw_touch_down"] = True
                    receipt["touch_events"].append({"type": "down", "ts": ts, "id": tid, "x": fx / 256.0, "y": fy / 256.0})
                elif op == 1:
                    serial, ts, tid = struct.unpack_from("<III", p, 0)
                    if tid in touch_active and tid in touch_moved:
                        touch_completed.add(tid)
                    touch_active.discard(tid)
                    touch_moved.discard(tid)
                    receipt["saw_touch_up"] = True
                    receipt["touch_events"].append({"type": "up", "ts": ts, "id": tid})
                elif op == 2:
                    ts, tid, fx, fy = struct.unpack_from("<IIii", p, 0)
                    if tid in touch_active:
                        touch_moved.add(tid)
                    receipt["saw_touch_motion"] = True
                    receipt["touch_events"].append({"type": "motion", "ts": ts, "id": tid, "x": fx / 256.0, "y": fy / 256.0})
            elif oid in buf_ids and op == 0:
                if oid in released:
                    raise RuntimeError("duplicate buffer release")
                released.add(oid)
                receipt["buffers_released"].append({"buffer_id": oid, "ts": time.time()})
        if receipt["errors"]:
            raise RuntimeError(str(receipt["errors"]))
        return True

    def wait_until(cond, timeout: float, stage: str):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if cond():
                return
            if not pump_once():
                raise RuntimeError("EOF during " + stage)
            if cond():
                return
        raise RuntimeError("timeout during " + stage)

    def captured(name):
        path = marker_path(name)
        if os.path.lexists(path):
            info = os.lstat(path)
            if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid():
                raise ValueError("invalid handshake marker " + name)
            with open(path, "r") as f:
                if f.read(4) != "ok":
                    raise ValueError("invalid handshake token " + name)
            return True
        return False

    def submit_frame(label: str, r: int, g: int, b: int, fw: int, fh: int):
        stride = fw * 4
        size = stride * fh
        tf = tempfile.TemporaryFile()
        tf.truncate(size)
        write_solid_xrgb(tf.fileno(), fw, fh, r, g, b)
        pool_id = alloc_id()
        send_msg(sock, shm_id, 0, struct.pack("<Ii", pool_id, size), fds=[tf.fileno()])
        buf_id = alloc_id()
        buf_ids.add(buf_id)
        send_msg(sock, pool_id, 0, struct.pack("<Iiiiii", buf_id, 0, fw, fh, stride, 1))
        send_msg(sock, surf_id, 1, struct.pack("<Iii", buf_id, 0, 0))
        send_msg(sock, surf_id, 2, struct.pack("<iiii", 0, 0, fw, fh))
        send_msg(sock, surf_id, 6)
        send_msg(sock, pool_id, 1)
        tf.close()
        receipt["frames_sent"].append({"label": label, "buffer_id": buf_id, "w": fw, "h": fh, "rgb": [r, g, b], "ts": time.time()})

    wait_until(lambda: initial_configured, 5.0, "initial xdg configure")

    def send_and_capture(label, rgb, fw, fh, marker):
        if os.path.lexists(marker_path(marker + "_captured")):
            raise RuntimeError("stale capture marker " + marker)
        submit_frame(label, *rgb, fw, fh)
        buf_id = receipt["frames_sent"][-1]["buffer_id"]
        write_marker(marker + "_ready", f"{fw}x{fh}" if marker == "blue" else "ok")
        wait_until(lambda: captured(marker + "_captured"), 15.0, marker + " capture")
        return buf_id

    if args.mode == "restart":
        send_and_capture("purple_restart", (165, 75, 225), args.width, args.height, "purple")
    else:
        # Acknowledge red capture before accepting input: only the subsequent
        # native drag may unlock the causal green stage.
        send_and_capture("red_initial", (235, 52, 52), args.width, args.height, "red")
        accept_touch = True
        write_marker("touch_ready")
        wait_until(lambda: bool(touch_completed), 15.0, "causal touch down/motion/up")
        # Set the configure baseline before GREEN, not at registry startup.
        resize_baseline = (cur_w, cur_h)
        send_and_capture("green_after_touch", (40, 200, 90), args.width, args.height, "green")
        wait_until(lambda: captured("rotated") and receipt["saw_host_resize_configure"], 15.0, "host rotation configure")
        rw, rh = cur_w, cur_h
        send_and_capture("blue_after_rotate", (45, 110, 245), min(rw, 1024), min(rh, 1024), "blue")

    wait_until(lambda: released == buf_ids, 5.0, "all buffer releases")
    sock.close()
    receipt["finished_at"] = time.time()
    with open(args.out, "x") as f:
        json.dump(receipt, f, indent=2)
    print(json.dumps({
        "mode": receipt["mode"],
        "globals": receipt["globals_count"],
        "touch_down": receipt["saw_touch_down"],
        "touch_motion": receipt["saw_touch_motion"],
        "touch_up": receipt["saw_touch_up"],
        "touch_count": len(receipt["touch_events"]),
        "host_resize_configure": receipt["saw_host_resize_configure"],
        "configures": receipt["configures"],
        "frames": [(x["label"], x["w"], x["h"], x["rgb"]) for x in receipt["frames_sent"]],
        "released": len(receipt["buffers_released"]),
        "errors": receipt["errors"],
    }, indent=2))


if __name__ == "__main__":
    main()
