#!/usr/bin/env python3
"""Install generated source in a disposable Windows checkout, never its branch."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path

# Reuse the already-proven protected Windows stack and real Terminal checks.
spec = importlib.util.spec_from_file_location("baseline", Path(__file__).with_name("verify-windows-smithay-convergence.py"))
baseline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(baseline)

PROFILE_TREE = "1e317844619d017459ca9d53cae283ce393953f2e44edd4e021fd04d77af843b"
EFFECTIVE_TREE = "f652dfc5b8bb665c065c59e390eaee38b504a24a6a6698fec42f931f871e6bb2"
TOUCH = baseline.TOUCH
PREFIX = "third_party/smithay/"
MARKER = PREFIX + ".cargo-ok"
META = {"LICENSE.txt", "Cargo.lock"}

def source_manifest(root):
    files = {}
    for path in root.rglob("*"):
        baseline.require(not path.is_symlink(), f"unexpected generated symlink: {path}")
        if path.is_file():
            files[path.relative_to(root).as_posix()] = baseline.sha(path.read_bytes())
    return files

def tree(files):
    h = hashlib.sha256()
    for path, digest in sorted(files.items()):
        h.update(len(path.encode()).to_bytes(8, "little"))
        h.update(path.encode())
        h.update(digest.encode())
    return h.hexdigest()

def main():
    p = argparse.ArgumentParser()
    p.add_argument("phase", choices=("prepare", "verify"))
    p.add_argument("--windows", type=Path, required=True)
    p.add_argument("--control", type=Path, required=True)
    p.add_argument("--control-head", required=True)
    p.add_argument("--generated", type=Path, required=True)
    p.add_argument("--backup", type=Path, required=True)
    p.add_argument("--profile-receipt", type=Path, required=True)
    p.add_argument("--evidence", type=Path, required=True)
    args = p.parse_args()
    windows = args.windows.resolve()
    control = args.control.resolve()
    generated = args.generated.resolve()
    backup = args.backup.resolve()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    baseline.require(baseline.head(windows) == baseline.WINDOWS, "Windows checkout pin changed")
    baseline.require(baseline.head(control) == args.control_head, "control checkout pin changed")
    baseline.require(baseline.head(windows.parent / "framebuffer-replace") == baseline.FRAMEBUFFER, "framebuffer pin changed")
    profile = json.loads(args.profile_receipt.read_text())
    files = profile["files"]
    baseline.require(profile["profile_tree_sha256"] == PROFILE_TREE and tree(files) == PROFILE_TREE and len(files) == 270,
                     "generated full profile identity mismatch")
    effective = {k:v for k,v in files.items() if k not in META}
    baseline.require(profile["effective_tree_sha256"] == EFFECTIVE_TREE and tree(effective) == EFFECTIVE_TREE and len(effective) == 268,
                     "generated effective identity mismatch")
    baseline.require(profile["root_locks_modified"] is False and len(profile["changed_files"]) == 68,
                     "profile receipt scope mismatch")
    before_file = evidence / "protected-before.json"
    vendor = windows / "third_party/smithay"
    if args.phase == "prepare":
        before = baseline.snapshot(windows, baseline.BEFORE)
        before_file.write_text(json.dumps(before, indent=2, sort_keys=True) + "\n")
        # Cross-check exact prior native Windows proof, not only the current
        # checkout. The compact manifest is an immutable source gate receipt.
        earlier = json.loads((control / "docs/evidence/smithay-windows-convergence-002/protected-manifest-compact.json").read_text())
        baseline.require(earlier.keys() == before.keys() and len(before) == 1055, "previous protected file set differs")
        for path, identity in before.items():
            baseline.require(identity["tracked_blob"] == earlier[path]["tracked_blob"] and
                             identity["sha256"] == earlier[path]["before_sha256"], f"prior source proof mismatch: {path}")
        legacy = {k[len(PREFIX):]:v["sha256"] for k,v in before.items() if k.startswith(PREFIX) and k != MARKER}
        legacy["src/input/touch/mod.rs"] = baseline.AFTER
        baseline.require(legacy == effective, "generated effective source does not reproduce Windows portable stack")
        baseline.require(source_manifest(generated) == files, "materialized profile bytes differ from receipt")
        terminal = baseline.materialize_terminal(windows)
        test = (control / baseline.TEST).read_bytes()
        baseline.require(baseline.blob(test) == baseline.TEST_BLOB, "focused public regression source changed")
        dest = windows / baseline.TEST
        baseline.require(not dest.exists(), "regression already exists in pinned checkout")
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(test)
        baseline.require(not backup.exists() and vendor.is_dir(), "invalid disposable backup path")
        vendor.rename(backup)
        try:
            generated.rename(vendor)
        except BaseException:
            backup.rename(vendor)
            raise
        (evidence / "prepare-profile.json").write_text(json.dumps({
            "windows": baseline.WINDOWS, "control": args.control_head, "terminal": baseline.TERMINAL,
            "framebuffer": baseline.FRAMEBUFFER, "terminal_sources": terminal, "test_blob": baseline.TEST_BLOB,
            "protected_file_count":len(before), "profile_tree_sha256":PROFILE_TREE,
            "effective_tree_sha256":EFFECTIVE_TREE, "vendor_backup_created":True, "no_fake_sources":True
        }, indent=2)+"\n")
        # Continue immediately into the exact post-install verification.
    before = json.loads(before_file.read_text())
    prep = json.loads((evidence / "prepare-profile.json").read_text())
    baseline.require(source_manifest(vendor) == files, "generated source tree changed")
    original = {k[len(PREFIX):]:v["sha256"] for k,v in before.items() if k.startswith(PREFIX)}
    baseline.require(source_manifest(backup) == original, "original disposable vendor backup changed")
    baseline.require(not (vendor / ".cargo-ok").exists(), "generated cargo marker must not be shipped")
    observed = {}
    for name, identity in before.items():
        if name == MARKER:
            baseline.require(not (windows / name).exists(), "legacy cargo marker still present")
            continue
        data = (windows / name).read_bytes()
        expected = baseline.AFTER if name == TOUCH else identity["sha256"]
        baseline.require(baseline.sha(data) == expected, f"protected path changed unexpectedly: {name}")
        observed[name] = {"before_sha256":identity["sha256"],"after_sha256":baseline.sha(data),"tracked_blob":identity["tracked_blob"]}
    baseline.require(baseline.blob((windows / baseline.TEST).read_bytes()) == baseline.TEST_BLOB, "test source changed")
    for item in prep["terminal_sources"]:
        baseline.require(baseline.sha((windows/item["path"]).read_bytes()) == item["sha256"], "Terminal source changed")
    changed = [x.decode("utf-8") for x in baseline.git(windows, "diff", "--name-only", "-z", "HEAD").split(b"\0") if x]
    baseline.require(set(changed) == {TOUCH,MARKER,"src/term/cell.rs","src/term/ffi_surface.rs"}, f"unexpected tracked changes {changed}")
    (evidence/"protected-generated.json").write_text(json.dumps(observed, indent=2, sort_keys=True)+"\n")
    receipt = {
        "windows":baseline.WINDOWS,"control":args.control_head,"profile_tree_sha256":PROFILE_TREE,
        "effective_tree_sha256":EFFECTIVE_TREE,"protected_original_count":len(before),"protected_unchanged":1053,
        "intended_common_touch_change":TOUCH,"omitted_legacy_metadata":MARKER,
        "added_authenticated_metadata":sorted(META),"portable_manifest_locks_unchanged":True,
        "original_vendor_backup_unchanged":True,"actual_profile_file_count":len(files),
        "effective_source_file_count":len(effective),"tracked_changes":changed,
        "license_sha256":files["LICENSE.txt"],"self_lock_sha256":files["Cargo.lock"]
    }
    (evidence/"profile-equivalence.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print(json.dumps(receipt,indent=2))

if __name__ == "__main__":
    main()
