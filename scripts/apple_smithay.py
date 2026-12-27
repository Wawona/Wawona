"""Select #277's verified common source only for this locked host invocation."""
import hashlib
import json
import os
import re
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


def common(verify=False):
    root = Path(os.environ["WWN_SMITHAY_BOOTSTRAP"]).resolve(strict=True)
    report = bootstrap(root, verify)
    source = root / ".deps/src/smithay-0.7.0"
    return source, report, "paths=" + json.dumps([str(source)], ensure_ascii=False)


def probe(out, lib):
    out.mkdir()
    lock = sha("Cargo.lock")
    info = dict(wawona=run("git", "rev-parse", "HEAD"), lock_sha256=lock,
                rustc=run("rustc", "-vV"), cargo=run("cargo", "-V"),
                xcode=run("xcodebuild", "-version"), profile="stock")
    config = []
    root = os.getenv("WWN_SMITHAY_BOOTSTRAP")
    if root:
        source, report, override = common()
        info.update(profile="common-cancel", bootstrap_commit=PIN, source=report)
        config = ["--config", override]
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
                _, checked, _ = common(verify=True)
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


def stamp(report):
    return "WWN_SMITHAY=" + report["source_key"] + ";WWN_PRODUCT=" + run("git", "rev-parse", "HEAD")


def check_stamp(path, report):
    records = re.findall(rb"WWN_SMITHAY=[0-9a-f]+;WWN_PRODUCT=[0-9a-f]+", path.read_bytes())
    check(records == [stamp(report).encode()], "wrong common profile or product in " + path.name)


def record(built, out):
    import tomllib
    source, report, _ = common(verify=True)
    lock = Path("target/wawona-lock/Cargo.lock")
    check(tomllib.loads(lock.read_text())["package"] == tomllib.loads(Path("Cargo.lock").read_text())["package"],
          "backend resolution differs from committed packages")
    archive = out / "lib/libwawona.a"
    depfile = built / "libwawona.d"
    deps = depfile.read_text().replace("\\ ", " ")
    check(str(source / TOUCH) in deps, "Cargo archive lacks common touch source")
    check(sha(archive) == sha(built / "libwawona.a"), "staged archive mismatch")
    check_stamp(archive, report)
    report.pop("cache_hit")
    evidence = dict(bootstrap_commit=PIN, source=report, profile="common-cancel",
                    product=run("git", "rev-parse", "HEAD"), target=built.parent.name,
                    cargo_profile=built.name, cargo=run("cargo", "-V"), rustc=run("rustc", "-vV"),
                    backend_lock_sha256=sha(lock), archive_sha256=sha(archive),
                    archive_bytes=archive.stat().st_size, depfile_sha256=sha(depfile))
    (out / "common.json").write_text(json.dumps(evidence, indent=2) + "\n")


def identity(out, exe, saved=None):
    _, report, _ = common(verify=True)
    report.pop("cache_hit")
    # Incremental builds can change archive member names even when the
    # universal executable stays identical. Keep each capture's own input.
    meta = (saved or out) / "common.json"
    evidence = json.loads(meta.read_text())
    staged = out / "lib/libwawona.a"
    archive = saved / "libwawona.a" if saved else staged
    check(evidence["source"] == report and evidence["bootstrap_commit"] == PIN
          and evidence["product"] == run("git", "rev-parse", "HEAD")
          and evidence["target"] == "aarch64-apple-ios-sim"
          and evidence["archive_sha256"] == sha(archive), "common backend mismatch")
    check_stamp(archive, report)
    check_stamp(exe, report)
    link = exe.parent.parent / "link.map"
    # The symbol table contains raw literal strings, including non-UTF-8 bytes.
    objects, header, symbols = link.read_bytes().partition(b"# Sections:")
    check(header, "missing link map section boundary")
    objects = objects.decode()
    live = symbols.split(b"# Dead Stripped Symbols:", 1)[0]
    for name in (b"WWNCoreInjectTouchCancel", b"WWNCoreStartOwnedShm", b"WWNExactFrameworkPin"):
        check(re.search(rb"\] _" + name + rb"$", live, re.M), "missing live symbol " + name.decode())
    entries = re.findall(r"^\[ *\d+\] (.*libwawona\.a)\(([^)]+)\)$", objects, re.M)
    check(entries and all(Path(path).resolve() == staged.resolve() for path, _ in entries),
          "link map uses wrong Wawona archive")
    linked = {name for _, name in entries}
    check(any(name.startswith("smithay-") for name in linked)
          and any(name.startswith("wawona-") for name in linked)
          and linked <= set(run("xcrun", "ar", "-t", archive).splitlines()),
          "link map members differ from archive")
    print("smithay_source=" + report["source_key"])
    print("backend_sha256=" + sha(meta))
    print("libwawona_sha256=" + evidence["archive_sha256"])
    print("link_map_sha256=" + sha(link))


if __name__ == "__main__":
    action, *args = sys.argv[1:]
    if action == "prepare":
        _, report, override = common()
        print(override)
        print(stamp(report))
    elif action == "probe":
        probe(Path(args[0]), args[1])
    elif action == "record":
        record(*map(Path, args))
    elif action == "identity":
        identity(*map(Path, args))
    else:
        raise SystemExit("unknown Apple profile action")
