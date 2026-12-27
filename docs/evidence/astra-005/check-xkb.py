"""Compile the packaged US map using only the bundle include path on macOS."""
from ctypes import CDLL, Structure, c_char_p, c_int, c_void_p, c_uint
from pathlib import Path
import sys

class Names(Structure):
    _fields_ = [(name, c_char_p) for name in ("rules", "model", "layout", "variant", "options")]

def bind(name, result, *args):
    fn = getattr(lib, "xkb_" + name)
    fn.argtypes, fn.restype = args, result
    return fn

lib = CDLL(str(next(Path(".deps/macosx/store").glob("*libxkbcommon-*/lib/libxkbcommon.0.dylib")).resolve()))
ctx = bind("context_new", c_void_p, c_int)(3)
if not ctx:
    raise RuntimeError("cannot create context")
root = Path(sys.argv[1]).resolve()
if not bind("context_include_path_append", c_int, c_void_p, c_char_p)(ctx, bytes(root)):
    raise RuntimeError("cannot add XKB root")
keymap = bind("keymap_new_from_names", c_void_p, c_void_p, c_void_p, c_int)(
    ctx, __import__("ctypes").byref(Names(b"evdev", b"pc105", b"us", b"", b"")), 0)
if not keymap:
    raise RuntimeError("bundle-only keymap compile failed")
state = bind("state_new", c_void_p, c_void_p)(keymap)
if not state:
    raise RuntimeError("cannot create keyboard state")
key = bind("keymap_key_by_name", c_uint, c_void_p, c_char_p)(keymap, b"AC01")
if bind("state_key_get_utf32", c_uint, c_void_p, c_uint)(state, key) != ord("a"):
    raise RuntimeError("US AC01 did not produce a")
print("evdev pc105 us AC01=a, bundle-only keymap")
for kind, ptr in (("state", state), ("keymap", keymap), ("context", ctx)):
    bind(kind + "_unref", None, c_void_p)(ptr)
