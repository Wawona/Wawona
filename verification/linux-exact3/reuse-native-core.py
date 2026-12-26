#!/usr/bin/python3
"""Fail-closed reuse of the exact previously linked Linux core.

Only known UI verification/receipt paths may differ from the authenticated
prior repository tree. Native source, build system, dependency identities and
ABI are otherwise byte-identical. No stale-cache or arbitrary archive fallback.
"""
import hashlib
import json
from pathlib import Path
import subprocess

CORE = Path("core-reuse")
EXPECTED = {
    "libwawona.so": "7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c",
    "build-receipt.json": "ee5615ed19861170b520e8731dab115a5f8a85b08798d0d122a0c1277f32afe3",
    "terminal-abi-files.txt": "826e27f30ff01f85d2f99999cd695c148dc791b27b85bc06a2e54760fb35d847",
    "wawona-source-sha.txt": "7ac93739c4cfb5ed747c76382cc78657757128b4a4fec123480ae1b23feda8c0",
    "wawona-git-tree.txt": "a58fabd6cba545e0b0fd8ddbe27dde568ae653ebdf3c5c5c43c2455310d896cf",
}
for name, digest in EXPECTED.items():
    path = CORE / name
    if path.is_symlink() or not path.is_file():
        raise RuntimeError(f"invalid core artifact file: {name}")
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise RuntimeError(f"immutable file digest mismatch: {name}")

prior_commit = (CORE / "wawona-source-sha.txt").read_text().strip()
if prior_commit != "974e14ea0d697830dcf7d203a724ab91ec136449":
    raise RuntimeError("unexpected original core checkout")
def tree(lines):
    return {path: meta for meta, path in (line.split("\t", 1) for line in lines.splitlines())}
previous = tree((CORE / "wawona-git-tree.txt").read_text())
current = tree(subprocess.check_output(["git", "ls-tree", "--full-tree", "-r", "HEAD"], text=True))
changed = sorted(path for path in previous.keys() | current.keys() if previous.get(path) != current.get(path))
allowed = {
    ".github/workflows/linux-exact3-product.yml",
    "verification/linux-exact3/responsive-v54.patch",
    "verification/linux-exact3/native-interaction.py",
    "verification/linux-exact3/run-product-profile.sh",
    "verification/linux-exact3/reuse-native-core.py",
}
for path in changed:
    if path not in allowed and not path.startswith(("docs/linux-exact3/evidence/native-resize-51962317949/", "docs/linux-exact3/evidence/native-routes-51969766379/")):
        raise RuntimeError(f"core source closure changed: {path}")
if (CORE / "terminal-abi-files.txt").read_bytes() != Path("evidence/terminal-abi-files.txt").read_bytes():
    raise RuntimeError("pinned Terminal ABI bytes differ")
receipt = json.loads((CORE / "build-receipt.json").read_text())
if receipt["target"] != "x86_64-unknown-linux-gnu" or receipt["profile"] != "dev":
    raise RuntimeError("previous native target/profile mismatch")
if receipt["features"] != ["smithay-protocols", "desktop-protocols"]:
    raise RuntimeError("previous native features mismatch")
if subprocess.check_output(["uname", "-m"], text=True).strip() != "x86_64":
    raise RuntimeError("runner machine mismatch")
if subprocess.check_output(["pkg-config", "--modversion", "xkbcommon"], text=True).strip() != receipt["xkbcommon"]:
    raise RuntimeError("native XKB ABI mismatch")
if subprocess.check_output(["getconf", "GNU_LIBC_VERSION"], text=True).strip() != "glibc 2.39":
    raise RuntimeError("native glibc ABI mismatch")
if subprocess.check_output(["git", "-C", "../framebuffer-replace", "rev-parse", "HEAD"], text=True).strip() != "5ae418aafcb011153f3fdefa19e8cc741f1918b7":
    raise RuntimeError("canonical framebuffer source pin mismatch")
evidence = {"mode": "verified immutable core reuse", "sourceRun": 51962317949,
    "sourceArtifact": 17918511544, "sourceCommit": prior_commit,
    "coreSha256": EXPECTED["libwawona.so"], "changedUiOnlyPaths": changed,
    "previousActualBuild": receipt}
Path("evidence/core-reuse.json").write_text(json.dumps(evidence, indent=2)+"\n")
print(json.dumps(evidence, indent=2))
