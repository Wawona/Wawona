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


def check_contacts(events, count):
    """Require distinct overlapping contacts and complete wire-order lifetimes."""
    active, started, moved = set(), set(), set()
    peak = 0
    for event in events:
        kind, tid = event["type"], event.get("id")
        if kind == "down" and tid is not None and tid not in started:
            active.add(tid)
            started.add(tid)
            peak = max(peak, len(active))
        elif kind == "motion" and tid in active:
            moved.add(tid)
        elif kind == "up" and tid in active:
            active.remove(tid)
        else:
            raise ValueError(f"unexpected touch event {event}, active={active}")
    if active or len(started) != count or peak != count or moved != started:
        raise ValueError(f"incomplete gesture: {started=} {moved=} {active=} {peak=}")


def check_releases(frames, releases):
    sent = [x["buffer_id"] for x in frames]
    freed = [x["buffer_id"] for x in releases]
    if not sent or len(set(sent)) != len(sent) or sorted(sent) != sorted(freed):
        raise ValueError(f"unmatched wl_buffer.release: {sent=} {freed=}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--socket", required=True)
    ap.add_argument("--sync-dir", required=True)
    ap.add_argument("--mode", choices=["full", "restart"], default="full")
    ap.add_argument("--width", type=int, default=320)
    ap.add_argument("--height", type=int, default=240)
    ap.add_argument("--out", required=True)
    ap.add_argument("--core-probe", action="store_true",
                    help="macOS ABI probe only, no UIKit or screenshot claims")
    args = ap.parse_args()

    os.makedirs(args.sync_dir, exist_ok=True)
    receipt = {
        "mode": args.mode,
        "lane": "macos-core-abi" if args.core_probe else "ios-xcuitest",
        "socket": args.socket,
        "globals_count": 0,
        "globals": [],
        "frames_sent": [],
        "buffers_released": [],
        "configures": [],
        "touch_events": [],
        "touch_frame_offsets": [],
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
        if args.core_probe:
            name = {"rotation_armed": "resize_armed", "rotated": "resized"}.get(name, name)
            name = "abi-" + name.replace("_captured", "_consumed")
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
    pending_size = None
    barriers = set()

    def pump_once():
        nonlocal cur_w, cur_h, configured, pending_size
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
                if pending_size:
                    cw, ch = pending_size
                    receipt["configures"].append({"w": cw, "h": ch, "ts": time.time(), "acked_serial": serial})
                    if cw > 0 and ch > 0:
                        cur_w, cur_h = cw, ch
                        if rotation_baseline and cw > ch and (cw, ch) != rotation_baseline:
                            receipt["saw_host_resize_configure"] = True
                    pending_size = None
            elif oid == toplevel_id and op == 0:
                pending_size = struct.unpack_from("<ii", p, 0)
            elif oid in barriers and op == 0:
                barriers.remove(oid)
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
                elif op == 3:
                    receipt["touch_frame_offsets"].append(len(receipt["touch_events"]))
                elif op == 4:
                    receipt["touch_events"].append({"type": "cancel"})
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

    def drain():
        callback = alloc_id()
        barriers.add(callback)
        send_msg(sock, 1, 0, struct.pack("<I", callback))
        wait_until(lambda: callback not in barriers, 5.0)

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

    failures = []
    if args.mode == "restart":
        submit_frame("purple_restart", 165, 75, 225, args.width, args.height)
        write_marker("purple_ready")
        wait_until(lambda: os.path.exists(marker_path("purple_captured")), 15.0)
        if args.core_probe:
            events = receipt["touch_events"]
            offsets = receipt["touch_frame_offsets"]
            cases = receipt["cancellation_cases"] = []

            def barrier(marker):
                wait_until(lambda: os.path.exists(marker_path(marker)), 5.0)
                drain()

            for case in ("pending", "framed", "mixed"):
                start, boundary = len(events), len(offsets)
                write_marker(case + "_armed")
                barrier(case + "_sent")
                ids = [5, 6] if case == "mixed" else [5]
                frames = [] if case == "pending" else [start + 1]
                if ([(e["type"], e.get("id")) for e in events[start:]] !=
                        [("down", i) for i in ids] or offsets[boundary:] != frames):
                    raise RuntimeError(f"{case}: wrong contacts or frame boundary")
                write_marker(case + "_down")
                barrier(case + "_cancel_sent")
                after = len(events)
                cases.append(dict(case=case, start=start, after_cancel=after))
                if events[start + len(ids):] != [{"type": "cancel"}] or offsets[boundary:] != frames:
                    failures.append(case + " expected exactly one cancel and no extra frame")
                write_marker(case + "_drained")
                barrier(case + "_late")
                if len(events) != after or offsets[boundary:] != frames:
                    failures.append(case + " stale events after cancellation")
            start, boundary = len(events), len(offsets)
            write_marker("reuse_armed")
            barrier("reuse_done")
            receipt["reuse_start"] = start
            check_contacts(events[start:], 2)
            if ([e["id"] for e in events[start:]] != [5, 6, 5, 6, 6, 5]
                    or offsets[boundary:] != [start + 2, start + 4, start + 6]):
                failures.append("incorrect slot reuse or framing")
    else:
        # 1. RED initial frame
        submit_frame("red_initial", 235, 52, 52, args.width, args.height)
        write_marker("red_ready")
        wait_until(lambda: os.path.exists(marker_path("red_captured")), 15.0)

        events = receipt["touch_events"]
        wait_until(lambda: receipt["saw_touch_up"], 15.0)
        check_contacts(events, 1)
        submit_frame("green_after_touch", 40, 200, 90, args.width, args.height)
        write_marker("green_ready")
        wait_until(lambda: os.path.exists(marker_path("green_captured")), 15.0)
        drain()
        check_contacts(events, 1)
        split = len(events)
        if not args.core_probe:
            write_marker("letterbox_armed")
            wait_until(lambda: os.path.exists(marker_path("letterbox_tapped")), 15.0)
            drain()
            if len(events) != split:
                raise RuntimeError("letterbox tap reached wl_touch")
            receipt["letterbox_event_count"] = 0
        write_marker("pinch_armed")
        wait_until(lambda: os.path.exists(marker_path("pinch_done")), 15.0)
        drain()
        check_contacts(events[split:], 2)
        receipt["pinch_start_index"] = split
        rotation_baseline = (cur_w, cur_h)
        write_marker("rotation_armed")
        wait_until(lambda: os.path.exists(marker_path("rotated")), 12.0)
        wait_until(lambda: receipt["saw_host_resize_configure"], 3.0)
        rw, rh = cur_w, cur_h
        if rw <= rh or (rw, rh) == rotation_baseline:
            raise RuntimeError("last acknowledged configure is not a landscape resize")
        submit_frame("blue_after_resize" if args.core_probe else "blue_after_rotate", 45, 110, 245, min(rw, 1024), min(rh, 1024))
        write_marker("blue_ready", f"{rw}x{rh}")
        wait_until(lambda: os.path.exists(marker_path("blue_captured")), 15.0)

    wait_until(lambda: len(receipt["buffers_released"]) >= len(buf_ids), 5.0)
    drain()
    check_releases(receipt["frames_sent"], receipt["buffers_released"])
    if args.mode == "full":
        check_contacts(events[split:], 2)
        if args.core_probe and receipt["touch_frame_offsets"] != [1, 2, 3, 5, 7, 9]:
            failures.append("incorrect drag or pinch frame boundaries")
    sock.close()
    receipt["errors"].extend(failures)
    receipt["finished_at"] = time.time()
    with open(args.out, "w") as f:
        json.dump(receipt, f, indent=2)
    if receipt["errors"]:
        raise RuntimeError(receipt["errors"])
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
