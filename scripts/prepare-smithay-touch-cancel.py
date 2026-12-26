#!/usr/bin/env python3
"""Materialize the narrow Smithay 0.7.0 touch cancellation fix.

Use only in an isolated workspace with a pinned Cargo.lock. This creates a
Cargo path patch and changes exactly Smithay's lock entry to source-less;
do not commit the generated lock or silently replace registry checksums.
"""
import argparse
import hashlib
import io
import json
import subprocess
import tarfile
import tomllib
import urllib.request
from pathlib import Path

VERSION = "0.7.0"
ARCHIVE_SHA = "740cea6927892bc182d5bf70c8f79806c8bc9f68f2fb96e55a30be171b63af98"
ORIGINAL_SHA = "c17ba2285e98f7b71bf411086e6355e2939120215d63a88ec1317941399a68f7"
PATCHED_SHA = "c11deb982f3794775c03170e04650d04a500d3ddba78db2d588f88e61cd7f1b5"
def sha(data):
    return hashlib.sha256(data).hexdigest()

def require(condition, message):
    if not condition:
        raise SystemExit(message)

def main():
    p = argparse.ArgumentParser()
    p.add_argument("workspace", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--archive", type=Path, help="Use a previously downloaded exact crate archive (offline)")
    args = p.parse_args()
    workspace = args.workspace.resolve()
    output = args.output.resolve()
    require(not output.exists(), "Smithay overlay output must be a new directory")
    require(workspace not in output.parents, "Keep generated source outside the workspace")
    lock = workspace / "Cargo.lock"
    original_lock = lock.read_bytes()
    packages = [x for x in tomllib.loads(original_lock.decode())["package"] if x["name"] == "smithay"]
    require(len(packages) == 1 and packages[0]["version"] == VERSION and
            packages[0].get("checksum") == ARCHIVE_SHA and
            packages[0].get("source") == "registry+https://github.com/rust-lang/crates.io-index",
            "Unexpected Smithay dependency pin; refuse to patch")
    if args.archive:
        archive = args.archive.read_bytes()
    else:
        with urllib.request.urlopen(f"https://static.crates.io/crates/smithay/smithay-{VERSION}.crate", timeout=60) as response:
            archive = response.read(8 * 1024 * 1024 + 1)
    require(len(archive) <= 8 * 1024 * 1024 and sha(archive) == ARCHIVE_SHA, "Smithay source archive hash mismatch")
    output.mkdir(parents=True)
    (output / "smithay-original.crate").write_bytes(archive)
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        for member in tar.getmembers():
            require((member.name == f"smithay-{VERSION}" or member.name.startswith(f"smithay-{VERSION}/")) and (member.isfile() or member.isdir()),
                    "Unexpected Smithay archive path/type")
        tar.extractall(output, filter="data")
    source = output / f"smithay-{VERSION}"
    touch = source / "src/input/touch/mod.rs"
    patch = workspace / "third_party/smithay-touch-cancel.patch"
    require((source / "LICENSE.txt").is_file(), "Missing upstream license")
    require(sha(touch.read_bytes()) == ORIGINAL_SHA, "Original touch source hash mismatch")
    subprocess.run(["patch", "--batch", "--forward", "--fuzz=0", "-p1", "-i", str(patch)],
                   cwd=source, check=True)
    require(sha(touch.read_bytes()) == PATCHED_SHA, "Patched touch source hash mismatch")
    old = (f'name = "smithay"\nversion = "{VERSION}"\n'
           f'source = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "{ARCHIVE_SHA}"\n').encode()
    new = f'name = "smithay"\nversion = "{VERSION}"\n'.encode()
    require(original_lock.count(old) == 1, "Unexpected Cargo.lock shape")
    patched_lock = original_lock.replace(old, new)
    require(patched_lock.replace(new, old) == original_lock, "Lock mutation is not reversible")
    require(len([x for x in tomllib.loads(patched_lock.decode())["package"] if x["name"] == "smithay"]) == 1,
            "Unexpected patched lock")
    (output / "Cargo.lock.original").write_bytes(original_lock)
    (output / "Cargo.lock.patched").write_bytes(patched_lock)
    (output / "cargo-overlay.toml").write_text("[patch.crates-io]\nsmithay = { path = " + json.dumps(str(source)) + " }\n")
    receipt = {"upstream": "https://github.com/Smithay/smithay/tree/v0.7.0", "license": "MIT",
               "version": VERSION, "archive_sha256": ARCHIVE_SHA,
               "original_touch_sha256": ORIGINAL_SHA, "patched_touch_sha256": PATCHED_SHA,
               "patch_sha256": sha(patch.read_bytes()), "original_lock_sha256": sha(original_lock),
               "patched_lock_sha256": sha(patched_lock)}
    (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    lock.write_bytes(patched_lock)
    print(json.dumps(receipt, indent=2))

if __name__ == "__main__":
    main()
