#!/usr/bin/env python3
"""Actual Linux wl_shm client buffer receipt from canonical libwawona.so.

This proves server/client transport and buffer contents, not the Exact product
GUI, native GTK presenter, hardware import, or physical device behavior.
"""
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib


class Buffer(c.Structure):
    _fields_ = [
        ("window_id", c.c_uint64), ("surface_id", c.c_uint32),
        ("buffer_id", c.c_uint64), ("width", c.c_uint32),
        ("height", c.c_uint32), ("stride", c.c_uint32),
        ("format", c.c_uint32), ("pixels", c.c_void_p),
        ("size", c.c_size_t), ("capacity", c.c_size_t),
        ("iosurface_id", c.c_uint32), ("cpu_y_flip", c.c_uint8),
        ("pad_present", c.c_uint8 * 3), ("top_origin_row_reverse", c.c_uint8),
        ("pad_scale", c.c_uint8 * 3), ("buffer_scale", c.c_uint32),
        ("content_seq", c.c_uint64),
    ]


assert Buffer.size.offset == 48
assert Buffer.buffer_scale.offset == 76
assert Buffer.content_seq.offset == 80


def bind(lib, name, args, result):
    fn = getattr(lib, name)
    fn.argtypes = args
    fn.restype = result
    return fn


def write_png(path, width, height, rgba):
    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff))
    rows = b"".join(b"\0" + rgba[y*width*4:(y+1)*width*4] for y in range(height))
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


def main():
    libpath = Path(sys.argv[1]).resolve()
    evidence = Path(sys.argv[2]).resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    client = shutil.which("gtk4-demo")
    if client is None:
        raise RuntimeError("install the real gtk-4-examples Wayland client")
    lib = c.CDLL(str(libpath))
    new = bind(lib, "WWNCoreNew", [], c.c_void_p)
    start = bind(lib, "WWNCoreStart", [c.c_void_p, c.c_char_p], c.c_bool)
    stop = bind(lib, "WWNCoreStop", [c.c_void_p], c.c_bool)
    free = bind(lib, "WWNCoreFree", [c.c_void_p], None)
    process = bind(lib, "WWNCoreProcessEvents", [c.c_void_p], c.c_bool)
    size = bind(lib, "WWNCoreSetOutputSize", [c.c_void_p, c.c_uint32, c.c_uint32, c.c_float], None)
    socket_path = bind(lib, "WWNCoreGetSocketPath", [c.c_void_p], c.c_void_p)
    free_string = bind(lib, "WWNStringFree", [c.c_void_p], None)
    pop = bind(lib, "WWNCorePopPendingBuffer", [c.c_void_p], c.POINTER(Buffer))
    release = bind(lib, "WWNBufferDataFree", [c.POINTER(Buffer)], None)
    with tempfile.TemporaryDirectory(prefix="wawona-core-proof-") as runtime:
        os.chmod(runtime, 0o700)
        os.environ["XDG_RUNTIME_DIR"] = runtime
        # This local proof must not bind the process-global bridge listener.
        os.environ["WWN_BRIDGE_PRESENT"] = "0"
        os.environ.pop("WAYLAND_SOCKET", None)
        core = new()
        if not core:
            raise RuntimeError("real core construction failed")
        started = False
        child = None
        try:
            started = bool(start(core, b"wawona-proof"))
            if not started:
                raise RuntimeError("real Wayland server failed to start")
            size(core, 800, 600, 1.0)
            raw_path = socket_path(core)
            if not raw_path:
                raise RuntimeError("core did not report an actual socket")
            try:
                socket = Path(c.string_at(raw_path).decode())
            finally:
                free_string(raw_path)
            if not socket.is_absolute():
                socket = Path(runtime) / socket
            if socket.parent != Path(runtime) or not socket.is_socket():
                raise RuntimeError("core socket is outside the isolated runtime")
            env = dict(os.environ, WAYLAND_DISPLAY=socket.name,
                       GDK_BACKEND="wayland", GSK_RENDERER="cairo")
            env.pop("DISPLAY", None)
            with (evidence / "client.log").open("wb") as log:
                child = subprocess.Popen([client], env=env, stdout=log, stderr=log)
                deadline = time.monotonic() + 25
                while time.monotonic() < deadline:
                    process(core)
                    if child.poll() is not None:
                        raise RuntimeError(f"real GTK Wayland client exited {child.returncode}")
                    while True:
                        pointer = pop(core)
                        if not pointer:
                            break
                        try:
                            b = pointer.contents
                            if not b.pixels or b.iosurface_id != 0:
                                continue
                            if not (0 < b.width <= 8192 and 0 < b.height <= 8192
                                    and b.stride >= b.width * 4
                                    and b.stride * b.height <= b.size <= 64 * 1024 * 1024
                                    and b.format in (0, 1)):
                                raise RuntimeError("invalid real SHM buffer shape")
                            raw = c.string_at(b.pixels, b.size)
                            rgba = bytearray()
                            ys = range(b.height-1, -1, -1) if b.top_origin_row_reverse else range(b.height)
                            for y in ys:
                                row = raw[y*b.stride:y*b.stride+b.width*4]
                                for i in range(0, len(row), 4):
                                    blue, green, red, alpha = row[i:i+4]
                                    rgba.extend((red, green, blue, 255 if b.format == 1 else alpha))
                            if len(set(rgba[0::4])) <= 1 and len(set(rgba[1::4])) <= 1 and len(set(rgba[2::4])) <= 1:
                                continue
                            (evidence / "client-shm.bin").write_bytes(raw)
                            png = evidence / "client-shm.png"
                            write_png(png, b.width, b.height, rgba)
                            receipt = {
                                "proof": "actual Wayland GTK client SHM buffer, not native presentation",
                                "client": Path(client).name,
                                "width": b.width, "height": b.height, "stride": b.stride,
                                "format": b.format, "bufferScale": b.buffer_scale,
                                "windowId": b.window_id, "surfaceId": b.surface_id,
                                "contentSeq": b.content_seq,
                                "topOriginRowReverse": bool(b.top_origin_row_reverse),
                                "rawSha256": hashlib.sha256(raw).hexdigest(),
                                "pngSha256": hashlib.sha256(png.read_bytes()).hexdigest(),
                            }
                            (evidence / "frame.json").write_text(json.dumps(receipt, indent=2) + "\n")
                            print(json.dumps(receipt))
                            return
                        finally:
                            release(pointer)
                    time.sleep(0.005)
                raise RuntimeError("no nonuniform actual wl_shm client buffer received")
        finally:
            if child is not None and child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
            if started:
                stop(core)
            free(core)


if __name__ == "__main__":
    main()
