#!/usr/bin/env python3
"""Disposable Windows Smithay common-cancel convergence evidence only.

Never edit platform manifests, locks, or portability sources. Materialize the
actual retired-terminal link targets from a pinned checkout, copy the exact
public TouchHandle tests, then copy only the verified common-cancel source
file after a real negative baseline.
"""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

WINDOWS = "7bdc3b9dd6144b393382b850a171f5a2904d7d36"
CONTROL = "7b2667fda6fcd6c04c43add94ea7d4aefe922c4a"
TERMINAL = "607f3f12acdc910726e4d852207d034510207cd7"
FRAMEBUFFER = "5ae418aafcb011153f3fdefa19e8cc741f1918b7"
TOUCH = "third_party/smithay/src/input/touch/mod.rs"
BEFORE = "c17ba2285e98f7b71bf411086e6355e2939120215d63a88ec1317941399a68f7"
AFTER = "c11deb982f3794775c03170e04650d04a500d3ddba78db2d588f88e61cd7f1b5"
TREE = "37d15fa5feb28fb7cafd35df585cd4eb08ddee2bfe25276a3f2d87401deae7e3"
TEST = "tests/smithay-touch-cancel.rs"
TEST_BLOB = "42dbcc29c1c84f04dc95518caec25844f8894552"
PROTECTED = [
    "Cargo.toml", "Cargo.lock", ".cargo/config.toml",
    "crates/wawona-portable-io", "crates/wawona-windows-host",
    "third_party/smithay", "third_party/wayland-backend", "third_party/wayland-sys",
    "third_party/wayland-server", "third_party/wayland-client", "third_party/wayland-scanner",
    "third_party/wayland-protocols", "third_party/wayland-protocols-wlr",
    "third_party/wayland-protocols-misc", "third_party/wayland-protocols-plasma",
    "third_party/wayland-protocols-hyprland", "third_party/xkbcommon", "third_party/xkb", "third_party/wayland",
]

def require(condition, message):
    if not condition:
        raise SystemExit(message)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def blob(data):
    return hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()

def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])

def head(repo):
    return git(repo, "rev-parse", "HEAD").decode().strip()

def tracked(repo, paths):
    records = git(repo, "ls-tree", "-r", "-z", "HEAD", "--", *paths)
    out = {}
    for raw in records.split(b"\0"):
        if not raw:
            continue
        meta, name = raw.split(b"\t", 1)
        mode, kind, object_id = meta.decode().split()
        path = name.decode("utf-8")
        require(path not in out, f"duplicate tracked path: {path}")
        out[path] = (mode, kind, object_id)
    return out

def snapshot(repo, expected_touch):
    entries = tracked(repo, PROTECTED)
    for group in PROTECTED:
        require(any(p == group or p.startswith(group + "/") for p in entries), f"missing protected path: {group}")
    files = {}
    for name, (mode, kind, oid) in entries.items():
        require(kind == "blob" and mode in ("100644", "100755", "120000"), f"unadmitted protected entry: {name}, {mode} {kind}")
        path = repo / name
        # Windows checkout deliberately stores Git symlink targets as plain
        # bytes. Verify those link blobs without dereferencing them.
        require(path.is_file() and not path.is_symlink(), f"protected source missing or unexpected symlink: {name}")
        content = path.read_bytes()
        digest = sha(content)
        actual = blob(content)
        if name == TOUCH:
            require(digest == expected_touch, f"touch source digest mismatch: {digest}")
            if expected_touch == BEFORE:
                require(actual == oid, "unpatched touch blob differs from pinned Windows source")
        else:
            require(actual == oid, f"protected source bytes differ from pinned blob: {name}")
        files[name] = {"tracked_mode": mode, "tracked_blob": oid, "actual_blob": actual, "sha256": digest}
    require(TOUCH in files, "touch source absent")
    require(files["third_party/smithay/Cargo.toml"]["tracked_blob"] == "ff54ae1e378e32225d94a3bab1191ffaae4a5dca",
            "unexpected Windows Smithay manifest")
    require(files["Cargo.lock"]["tracked_blob"] == "221e48aeef3da3c20bbabe9a3f63f96520212695",
            "unexpected Windows root lock")
    return files

def materialize_terminal(repo):
    terminal = (repo / ".deps/src/terminal").resolve()
    require(head(terminal) == TERMINAL, "Terminal source pin mismatch")
    proofs = []
    for name in ("src/term/cell.rs", "src/term/ffi_surface.rs"):
        info = tracked(repo, [name])
        require(name in info, f"missing tracked terminal path {name}")
        mode, _, oid = info[name]
        path = repo / name
        if mode == "120000":
            raw = git(repo, "show", "HEAD:" + name)
            require(blob(raw) == oid, "unexpected link blob")
            link = raw.decode("utf-8")
            source = (path.parent / link).resolve(strict=True)
            require(source.is_relative_to(terminal) and source.is_file(), f"unadmitted terminal link target {link}")
            data = source.read_bytes()
            if path.is_symlink():
                path.unlink()
            else:
                require(path.read_bytes() == raw, "checked-out terminal link placeholder changed")
            path.write_bytes(data)
            require(path.read_bytes() == data, "terminal source materialization mismatch")
            proofs.append({"path": name, "tracked_link_blob": oid, "actual_pinned_source": str(source.relative_to(terminal)), "sha256": sha(data)})
        else:
            require(mode in ("100644", "100755") and blob(path.read_bytes()) == oid,
                    "unexpected terminal regular source")
            proofs.append({"path": name, "tracked_blob": oid, "sha256": sha(path.read_bytes())})
    return proofs

def main():
    p = argparse.ArgumentParser()
    p.add_argument("phase", choices=("prepare", "patch", "verify"))
    p.add_argument("--windows", type=Path, required=True)
    p.add_argument("--control", type=Path, required=True)
    p.add_argument("--materialized", type=Path, required=True)
    p.add_argument("--source-receipt", type=Path, required=True)
    p.add_argument("--evidence", type=Path, required=True)
    args = p.parse_args()
    windows = args.windows.resolve()
    control = args.control.resolve()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    require(head(windows) == WINDOWS, "Windows checkout pin changed")
    require(head(control) == CONTROL, "verified source bootstrap checkout pin changed")
    require(head(windows.parent / "framebuffer-replace") == FRAMEBUFFER, "framebuffer pin mismatch")
    src = json.loads(args.source_receipt.read_text())
    require(src["tree_sha256"] == TREE and src["file_count"] == 270 and src["patched_touch_sha256"] == AFTER,
            "common source bootstrap receipt mismatch")
    corrected = (args.materialized / "src/input/touch/mod.rs").read_bytes()
    require(sha(corrected) == AFTER, "verified common touch source bytes changed")
    before_file = evidence / "protected-before.json"
    if args.phase == "prepare":
        before = snapshot(windows, BEFORE)
        require(before[TOUCH]["tracked_blob"] == "723148b225d721980fbba12d2b1b77f06ab41d00", "unexpected Windows touch blob")
        before_file.write_text(json.dumps(before, indent=2, sort_keys=True) + "\n")
        terminal = materialize_terminal(windows)
        test = (control / TEST).read_bytes()
        require(blob(test) == TEST_BLOB, "focused public regression source changed")
        dest = windows / TEST
        require(not dest.exists(), "focused regression already exists in pinned Windows checkout")
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(test)
        (evidence / "prepare.json").write_text(json.dumps({
            "windows": WINDOWS, "verified_control": CONTROL, "terminal": TERMINAL,
            "framebuffer": FRAMEBUFFER, "terminal_sources": terminal, "test_blob": TEST_BLOB,
            "protected_file_count": len(before), "stock_tree": TREE,
            "windows_touch_before_sha256": BEFORE, "windows_touch_after_sha256": AFTER,
            "no_fake_sources": True,
        }, indent=2) + "\n")
        return
    before = json.loads(before_file.read_text())
    require(blob((windows / TEST).read_bytes()) == TEST_BLOB, "test source changed")
    if args.phase == "patch":
        require(snapshot(windows, BEFORE) == before, "portable source changed during negative baseline")
        (windows / TOUCH).write_bytes(corrected)
        require(sha((windows / TOUCH).read_bytes()) == AFTER, "patched touch bytes changed")
    actual_touch = sha((windows / TOUCH).read_bytes())
    require(actual_touch in (BEFORE, AFTER), "unexpected touch contents")
    final = snapshot(windows, actual_touch)
    require(before.keys() == final.keys(), "protected file set changed")
    changed = [p for p in before if before[p] != final[p]]
    require(changed == ([TOUCH] if actual_touch == AFTER else []), "manifest, lock or portability source changed")
    (evidence / "protected-after.json").write_text(json.dumps(final, indent=2, sort_keys=True) + "\n")
    changes = [p.decode("utf-8") for p in git(windows, "diff", "--name-only", "-z", "HEAD").split(b"\0") if p]
    require(set(changes) <= {TOUCH, "src/term/cell.rs", "src/term/ffi_surface.rs"}, f"unexpected tracked changes: {changes}")
    prepare = json.loads((evidence / "prepare.json").read_text())
    for item in prepare["terminal_sources"]:
        require(sha((windows / item["path"]).read_bytes()) == item["sha256"], "materialized Terminal source changed")
    receipt = {
        "tracked_changes": changes,
        "windows": WINDOWS, "verified_control": CONTROL, "protected_file_count": len(before),
        "changed_protected_paths": changed, "actual_touch_sha256": actual_touch,
        "windows_manifest_lock_and_portable_sources_identical": True,
        "windows_smithay_manifest_sha256": final["third_party/smithay/Cargo.toml"]["sha256"],
        "windows_root_manifest_sha256": final["Cargo.toml"]["sha256"],
        "windows_root_lock_sha256": final["Cargo.lock"]["sha256"],
        "wayland_backend_lock_sha256": final["third_party/wayland-backend/Cargo.lock"]["sha256"],
    }
    (evidence / "convergence-source.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(receipt, indent=2))

if __name__ == "__main__":
    main()
