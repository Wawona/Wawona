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
        sock.sendmsg([msg], anc)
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
        if size < 8 or len(buf) < size:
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

    os.makedirs(args.sync_dir, exist_ok=True)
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
    sock.connect(args.socket)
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
        with open(marker_path(name), "w") as f:
            f.write(text)

    # Registry sync
    reg_id = alloc_id()
    send_msg(sock, 1, 1, struct.pack("<I", reg_id))
    sync_cb = alloc_id()
    send_msg(sock, 1, 0, struct.pack("<I", sync_cb))
    globals_map = {}
    sync_done = False
    deadline = time.time() + 5.0
    while not sync_done and time.time() < deadline:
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
        raise RuntimeError(("registry sync failed", receipt["errors"]))
    receipt["globals_count"] = len(receipt["globals"])

    required = {
        "wl_compositor", "wl_subcompositor", "wl_seat", "wl_shm",
        "wl_output", "xdg_wm_base", "zwp_text_input_manager_v3",
    }
    missing = required - globals_map.keys()
    unexpected = globals_map.keys() - required - {"zxdg_output_manager_v1"}
    if missing or unexpected:
        raise RuntimeError(f"registry mismatch: {missing=} {unexpected=}")

    def bind(iface: str, max_ver: int):
        if iface not in globals_map:
            return None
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

    configured = False
    rotation_baseline = None

    def pump_once():
        nonlocal cur_w, cur_h, configured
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
                configured = True
                (serial,) = struct.unpack_from("<I", p, 0)
                send_msg(sock, xdg_surf_id, 4, struct.pack("<I", serial))
            elif oid == toplevel_id and op == 0:
                cw, ch = struct.unpack_from("<ii", p, 0)
                receipt["configures"].append({"w": cw, "h": ch, "ts": time.time()})
                if cw > 0 and ch > 0:
                    cur_w, cur_h = cw, ch
                    if rotation_baseline and cw > ch and (cw, ch) != rotation_baseline:
                        receipt["saw_host_resize_configure"] = True
            elif touch_id and oid == touch_id:
                if op == 0:
                    serial, ts, _s, tid, fx, fy = struct.unpack_from("<IIIIii", p, 0)
                    receipt["saw_touch_down"] = True
                    receipt["touch_events"].append({"type": "down", "ts": ts, "id": tid, "x": fx / 256.0, "y": fy / 256.0})
                elif op == 1:
                    serial, ts, tid = struct.unpack_from("<III", p, 0)
                    receipt["saw_touch_up"] = True
                    receipt["touch_events"].append({"type": "up", "ts": ts, "id": tid})
                elif op == 2:
                    ts, tid, fx, fy = struct.unpack_from("<IIii", p, 0)
                    receipt["saw_touch_motion"] = True
                    receipt["touch_events"].append({"type": "motion", "ts": ts, "id": tid, "x": fx / 256.0, "y": fy / 256.0})
            elif oid in buf_ids and op == 0:
                receipt["buffers_released"].append({"buffer_id": oid, "ts": time.time()})
        return True

    def wait_until(cond, timeout: float):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if not pump_once():
                receipt["errors"].append("EOF while waiting")
                raise ConnectionError(receipt["errors"])
            if receipt["errors"]:
                raise RuntimeError(receipt["errors"])
            if cond():
                return True
        raise TimeoutError("Handshake timed out")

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

    wait_until(lambda: configured, 10.0)

    if args.mode == "restart":
        submit_frame("purple_restart", 165, 75, 225, args.width, args.height)
        write_marker("purple_ready")
        wait_until(lambda: os.path.exists(marker_path("purple_captured")), 15.0)
    else:
        # 1. RED initial frame
        submit_frame("red_initial", 235, 52, 52, args.width, args.height)
        write_marker("red_ready")
        wait_until(lambda: os.path.exists(marker_path("red_captured")), 15.0)

        # 2. Wait strictly for real native wl_touch before switching to GREEN
        wait_until(lambda: receipt["saw_touch_down"] and receipt["saw_touch_motion"] and receipt["saw_touch_up"], 15.0)
        if receipt["saw_touch_down"]:
            submit_frame("green_after_touch", 40, 200, 90, args.width, args.height)
            write_marker("green_ready")
            wait_until(lambda: os.path.exists(marker_path("green_captured")), 15.0)

        rotation_baseline = (cur_w, cur_h)
        write_marker("rotation_armed")
        wait_until(lambda: os.path.exists(marker_path("rotated")), 12.0)
        wait_until(lambda: receipt["saw_host_resize_configure"], 3.0)
        rw, rh = cur_w, cur_h
        submit_frame("blue_after_rotate", 45, 110, 245, min(rw, 1024), min(rh, 1024))
        write_marker("blue_ready", f"{rw}x{rh}")
        wait_until(lambda: os.path.exists(marker_path("blue_captured")), 15.0)

    sock.close()
    receipt["finished_at"] = time.time()
    with open(args.out, "w") as f:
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
