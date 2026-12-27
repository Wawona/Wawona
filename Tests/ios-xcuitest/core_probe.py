"""macOS host test for the existing C ABI and wire client. No UIKit or rendering."""
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

U, Q, P = c.c_uint32, c.c_uint64, c.c_void_p
CLIENT = Path(__file__).with_name("wl_shm_handshake_client.py")


class Buffer(c.Structure):
    # Prefix of CBufferData. Rust owns and frees the complete allocation.
    _fields_ = [("window", Q), ("surface", U), ("buffer", Q), ("width", U),
                ("height", U), ("stride", U), ("format", U), ("pixels", P),
                ("size", c.c_size_t)]


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def ms():
    return int(time.monotonic() * 1000) & 0xffffffff


def bind(lib, name, result, *args):
    fn = getattr(lib, "WWN" + name)
    fn.argtypes = args
    fn.restype = result
    return fn


def session(lib, out, runtime, mode):
    runtime.mkdir(mode=0o700)
    sync = out / mode
    sync.mkdir()
    core = bind(lib, "CoreNew", P)()
    require(core, "core creation failed")
    start = bind(lib, "CoreStartOwnedShm", c.c_bool, P, c.c_char_p)
    running = bind(lib, "CoreIsRunning", c.c_bool, P)
    stop = bind(lib, "CoreStop", c.c_bool, P)
    free = bind(lib, "CoreFree", None, P)
    pump = bind(lib, "CoreProcessEvents", c.c_bool, P)
    flush = bind(lib, "CoreFlushClients", None, P)
    clients = bind(lib, "CoreGetClientCount", U, P)
    output = bind(lib, "CoreSetOutputSize", None, P, U, U, c.c_float)
    resize = bind(lib, "CoreInjectWindowResize", None, P, Q, U, U)
    pop = bind(lib, "CorePopPendingBuffer", c.POINTER(Buffer), P)
    consumed = bind(lib, "CoreNotifyBufferConsumed", None, P, U, Q, U)
    release = bind(lib, "BufferDataFree", None, c.POINTER(Buffer))
    frame = bind(lib, "CoreInject_touch_frame", None, P)
    cancel = bind(lib, "CoreInjectTouchCancel", None, P)
    up = bind(lib, "CoreInjectTouchUpForWindow", None, P, Q, c.c_int32, U)
    down, motion = [bind(lib, "CoreInjectTouch" + kind + "ForWindow", None,
                         P, Q, c.c_int32, c.c_double, c.c_double, U)
                    for kind in ("Down", "Motion")]
    child = None
    sock = runtime / "wayland-0"
    samples = []
    path = lambda name: sync / ("abi-" + name)
    try:
        require(start(core, bytes(runtime)) and running(core), "owned start failed")
        require(sock.is_socket(), "owned socket missing")
        inode = sock.stat().st_ino
        other = bind(lib, "CoreNew", P)()
        require(other, "second core creation failed")
        try:
            require(not start(other, bytes(runtime)), "duplicate owner admitted")
        finally:
            free(other)
        require(sock.stat().st_ino == inode, "contender replaced listener")
        output(core, 390, 844, 1)
        bind(lib, "CoreSetHostSeatMode", None, P, U)(core, 0)
        child = subprocess.Popen([sys.executable, str(CLIENT), "--core-probe",
                                  "--socket", str(sock), "--sync-dir", str(sync),
                                  "--mode", mode, "--out", str(out / (mode + ".json"))])

        def wait(condition, description):
            deadline = time.monotonic() + 15
            while True:
                pump(core)
                flush(core)
                if condition():
                    return
                require(child.poll() in (None, 0), f"client failed during {description}")
                require(time.monotonic() < deadline, "timeout: " + description)
                time.sleep(0.002)

        def read_frame(label, rgb, size=(320, 240)):
            wait(lambda: path(label + "_ready").exists(), label)
            pending = []
            def take():
                buf = pop(core)
                if buf:
                    pending.append(buf)
                return bool(pending)
            wait(take, label + " buffer")
            ptr = pending[0]
            b = ptr.contents
            try:
                require(clients(core) == 1, "wrong client count")
                require((b.width, b.height) == size and b.stride == b.width * 4
                        and b.pixels and b.size == b.height * b.stride, "invalid buffer shape")
                raw = c.string_at(b.pixels, b.size)
                expected = bytes([*reversed(rgb), 255]) * (b.width * b.height)
                require(raw == expected, f"{label}: unexpected bytes {raw[:4].hex()}")
                samples.append(dict(label=label, rgb=rgb, width=b.width, height=b.height,
                                    buffer=b.buffer, window=b.window, surface=b.surface,
                                    sha256=hashlib.sha256(raw).hexdigest()))
                print(samples[-1], flush=True)
                window = b.window
                consumed(core, b.surface, b.buffer, ms())
            finally:
                release(ptr)
            flush(core)
            path(label + "_consumed").touch()
            return window

        if mode == "full":
            window = read_frame("red", (235, 52, 52))
            down(core, window, 1, 120, 100, ms())
            frame(core)
            motion(core, window, 1, 140, 110, ms())
            frame(core)
            up(core, window, 1, ms())
            frame(core)
            read_frame("green", (40, 200, 90))
            wait(lambda: path("pinch_armed").exists(), "two contacts")
            for tid, x in [(3, 100), (4, 220)]:
                down(core, window, tid, x, 120, ms())
            frame(core)
            for tid, x in [(3, 130), (4, 190)]:
                motion(core, window, tid, x, 120, ms())
            frame(core)
            for tid in (3, 4):
                up(core, window, tid, ms())
            frame(core)
            flush(core)
            path("pinch_done").touch()
            wait(lambda: path("resize_armed").exists(), "resize")
            output(core, 844, 390, 1)
            resize(core, window, 844, 390)
            flush(core)
            path("resized").touch()
            read_frame("blue", (45, 110, 245), (844, 390))
        else:
            window = read_frame("purple", (165, 75, 225))
            def signal(name):
                flush(core)
                path(name).touch()

            for case in ("pending", "framed", "mixed"):
                wait(lambda: path(case + "_armed").exists(), case)
                down(core, window, 5, 130, 100, ms())
                if case != "pending":
                    frame(core)
                if case == "mixed":
                    down(core, window, 6, 190, 100, ms())
                signal(case + "_sent")
                wait(lambda: path(case + "_down").exists(), case + " contacts")
                cancel(core)
                signal(case + "_cancel_sent")
                wait(lambda: path(case + "_drained").exists(), case + " cancel")
                # No duplicate cancellation, late up or frame may escape.
                cancel(core)
                up(core, window, 5, ms())
                if case == "mixed":
                    up(core, window, 6, ms())
                frame(core)
                signal(case + "_late")
            wait(lambda: path("reuse_armed").exists(), "reuse")
            for tid in (5, 6):
                down(core, window, tid, 20 * tid, 120, ms())
            frame(core)
            for tid in (5, 6):
                motion(core, window, tid, 20 * tid, 140, ms())
            frame(core)
            for tid in (6, 5):
                up(core, window, tid, ms())
            frame(core)
            signal("reuse_done")
        wait(lambda: child.poll() is not None, "client exit")
        status = child.wait()
        wait(lambda: clients(core) == 0, "disconnect")
        require(sock.is_socket() and sock.stat().st_ino == inode, "listener lost before stop")
        require(stop(core) and not running(core), "stop failed")
        require(not sock.exists(), "socket survived stop")
    finally:
        if child and child.poll() is None:
            child.terminate()
            child.wait(timeout=5)
        if running(core):
            stop(core)
        free(core)
    runtime.rmdir()
    return dict(mode=mode, client_exit=status, samples=samples, socket=str(sock), listener_inode=inode,
                contender_rejected=True, clients_after_disconnect=0, unlinked_at_stop=True)


if __name__ == "__main__":
    library, destination = map(Path, sys.argv[1:])
    build = json.loads((destination / "build.json").read_text())
    sha256 = hashlib.sha256(library.read_bytes()).hexdigest()
    require(sha256 == build["wawona_artifact"]["sha256"], "library differs from Cargo artifact")
    require(Buffer.size.offset == 48, "incompatible ABI")
    shared = c.CDLL(str(library.resolve()))
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="wwn-") as temp:
        results = [session(shared, destination, Path(temp) / mode, mode)
                   for mode in ("full", "restart")]
    (destination / "abi.json").write_text(json.dumps({
        "lane": "macos-core-abi", "input": "host injection", "screenshots": [],
        "library_sha256": hashlib.sha256(library.read_bytes()).hexdigest(),
        "sessions": results}, indent=2) + "\n")
    require(all(s["client_exit"] == 0 for s in results), "wire client failed")
