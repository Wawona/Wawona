"""Select #277's verified common source only for this locked host invocation."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

PIN = "7b2667fda6fcd6c04c43add94ea7d4aefe922c4a"
TOUCH = "src/input/touch/mod.rs"
STOCK = "c17ba2285e98f7b71bf411086e6355e2939120215d63a88ec1317941399a68f7"


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def run(*args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs).strip()


def bootstrap(root, verify=False):
    def git(*args):
        return run("git", "-C", root, *args)

    check(git("rev-parse", "HEAD") == PIN, "expected #277 common profile commit")
    check(not git("status", "--porcelain", "--", "xtask", "crates", "third_party",
                  "Cargo.lock", ".cargo", "rust-toolchain.toml"), "dirty bootstrap inputs")
    check(sha(root / "Cargo.lock") == sha("Cargo.lock"), "different lock profiles")
    expected = json.loads(git("show", PIN + ":docs/evidence/smithay-source-bootstrap-003/macos-15/verified.json"))
    archive = Path(os.environ["WWN_SMITHAY_ARCHIVE"]).resolve(strict=True)
    env = dict(os.environ, CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="env",
               CARGO_TARGET_DIR=str(Path("xtask/target").resolve()))
    env.pop("CARGO_PROFILE_DEV_DEBUG", None)
    report = json.loads(run("cargo", "run", "--offline", "--locked", "--manifest-path",
                            "xtask/Cargo.toml", "--bin", "source-patch-bootstrap", "--",
                            "smithay", "--archive", archive, *(["--check"] if verify else []),
                            cwd=root, env=env))
    for key in ("source_key", "tree_sha256", "archive_sha256", "patch_sha256",
                "bootstrap_source_sha256", "file_count"):
        check(report[key] == expected[key], "unexpected " + key)
    check(report["cargo_root_lock_sha256"] == expected["root_lock_sha256"], "wrong lock hash")
    del report["files"]
    return report


def main(out, lib):
    out.mkdir()
    lock = sha("Cargo.lock")
    info = dict(wawona=run("git", "rev-parse", "HEAD"), lock_sha256=lock,
                rustc=run("rustc", "-vV"), cargo=run("cargo", "-V"),
                xcode=run("xcodebuild", "-version"), profile="stock")
    config = []
    root = os.getenv("WWN_SMITHAY_BOOTSTRAP")
    if root:
        root = Path(root).resolve(strict=True)
        info.update(profile="common-cancel", bootstrap_commit=PIN, source=bootstrap(root))
        source = root / ".deps/src/smithay-0.7.0"
        config = ["--config", "paths=" + json.dumps([str(source)], ensure_ascii=False)]
    args = ["cargo", "rustc", *config, "--offline", "--locked", "-j", "1", "--lib",
            "--crate-type", "cdylib", "--no-default-features", "--message-format=json-render-diagnostics",
            "--features", "profile-store-safe-remote", "--", "-L", "native=" + lib]
    rows = [json.loads(line) for line in run(*args).splitlines()]
    for name, suffix in (("smithay", ".rlib"), ("wawona", ".dylib")):
        matches = [(r, Path(f)) for r in rows if r["reason"] == "compiler-artifact"
                   and r["target"]["name"] == name for f in r["filenames"] if f.endswith(suffix)]
        check(len(matches) == 1, "ambiguous Cargo artifact " + name)
        row, artifact = matches[0]
        info[name + "_artifact"] = dict(file=artifact.name, sha256=sha(artifact),
                                        bytes=artifact.stat().st_size, features=row["features"])
        if name == "smithay":
            actual = Path(row["manifest_path"]).parent.resolve()
            if root:
                check(actual == source, "wrong Smithay path")
                checked = bootstrap(root, verify=True)
                check(checked["source_key"] == info["source"]["source_key"], "changed source")
            else:
                check(row["package_id"].startswith("registry+") and sha(actual / TOUCH) == STOCK,
                      "stock control must resolve registry Smithay")
            info["touch_sha256"] = sha(actual / TOUCH)
        elif root:
            deps = artifact.with_suffix(".d").read_text().replace("\\ ", " ")
            check(str(source / TOUCH) in deps, "linked dylib lacks common touch dependency")
    check(lock == sha("Cargo.lock"), "root lock changed")
    (out / "build.json").write_text(json.dumps(info, indent=2) + "\n")
    print(artifact.resolve())


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2])
