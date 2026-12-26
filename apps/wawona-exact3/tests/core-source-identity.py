#!/usr/bin/env python3
"""Content identity of a clean, immutable Wawona core source tree.

Do not depend on filesystem mtimes or checkout path. Only evidence captures
and known browser-only module/test inputs are excluded; build scripts,
configuration, native resources and all other tracked inputs are included.
"""
import argparse
import hashlib
import subprocess
from pathlib import Path


def source_identity(repo: Path) -> str:
    def git(*args):
        return subprocess.check_output(["git", "-C", str(repo), *args])

    if subprocess.run(["git", "-C", str(repo), "diff", "--quiet", "HEAD"]).returncode:
        raise SystemExit("core source identity requires a clean tracked tree")
    if git("ls-files","--others","--exclude-standard","-z"):
        raise SystemExit("core source identity refuses untracked compile inputs")
    out = git("ls-tree", "-r", "-z", "HEAD")
    digest = hashlib.sha256()
    for row in out.split(b"\0"):
        if not row:
            continue
        path = row.split(b"\t", 1)[1]
        if path.startswith(b"docs/evidence/"):
            continue
        if path.startswith(b"apps/wawona-exact3/tests/browser-") and path.endswith(b".mjs"):
            continue
        if path.startswith(b"apps/wawona-exact3/modules/") and b"/web/" in path:
            continue
        digest.update(row + b"\0")
    return digest.hexdigest()


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("repo", type=Path)
    print(source_identity(p.parse_args().repo))
