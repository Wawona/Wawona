#!/usr/bin/env python3
"""Add ONLY a temporary diagnostic executable and hook to canonical build staging.
Run in a fresh isolated original stock source checkout, verified before mutation.
No APK, Kotlin/AGP assembly, signing, or publication.
"""
from pathlib import Path
import hashlib, shutil, subprocess, sys
root,checkpoint,out=map(lambda x:Path(x).resolve(),sys.argv[1:4])
here=Path(__file__).resolve().parent
def run(*args): return subprocess.check_output(args, text=True).strip()
assert run("git","-C",str(root),"write-tree")=="4d4c6d36070de7399cb65ab62c7bd7c5dc3cb6b0"
assert run("git","-C",str(root),"diff","--name-only")==""
assert not out.exists()
out.mkdir(parents=True)
for name,sha in {
    "host/assets/app.plan":"d2682e527ec4293455fb8b74f54110572068fe0e90d233f6ddb0fffdf3f93732",
    "host/assets/app.ibc":"adfc4bb8619e279a8a9ce990a3fe6f408273d6ecc458ec5e2e5e9d58f03fa2d6",
}.items(): assert hashlib.sha256((checkpoint/name).read_bytes()).hexdigest()==sha
fix=here/"wear-platform-identity.patch"
assert hashlib.sha256(fix.read_bytes()).hexdigest()=="43505a6db9de1ef460fed6614c333746ce35dd47b4ea71e7f15433a41144ff6d"
subprocess.run(["git","-C",str(root),"apply","--check",str(fix)],check=True)
shutil.copy2(fix,out/fix.name)
lib=root/"android/hybrid/src/lib.rs"
lib.write_text(lib.read_text()+"\n#[cfg(exact_product_boot_probe)]\n#[doc(hidden)]\npub mod exact_product_boot_probe;\n")
shutil.copy2(here/"exact_product_boot_probe.rs",lib.with_name("exact_product_boot_probe.rs"))
example=root/"android/hybrid/examples/exact_wear_product_boot_probe.rs"
example.parent.mkdir(exist_ok=True)
assert not example.exists()
shutil.copy2(here/"example.rs",example)
build=root/"android/hybrid/build.sh"
old=build.read_text()
from_text='''if ! host_tool contract \\
    build "$app_dir/app.contract" --target android -o "$stage/assets/app.plan" --json > "$stage/contract.json"; then
    cat "$stage/contract.json" >&2
    exit 1
fi'''
to_text='''# Diagnostic uses the exact already-compiled, retained app Plan and IBC.
cp "$EXACT_PRODUCT_PROBE_CHECKPOINT/host/assets/app.plan" "$stage/assets/app.plan"
cp "$EXACT_PRODUCT_PROBE_CHECKPOINT/host/assets/app.ibc" "$stage/assets/app.ibc"
printf '%s  %s\\n' d2682e527ec4293455fb8b74f54110572068fe0e90d233f6ddb0fffdf3f93732 "$stage/assets/app.plan" | sha256sum -c
printf '%s  %s\\n' adfc4bb8619e279a8a9ce990a3fe6f408273d6ecc458ec5e2e5e9d58f03fa2d6 "$stage/assets/app.ibc" | sha256sum -c'''
assert old.count(from_text)==1
old=old.replace(from_text,to_text)
# The archived, already-built exact host tool is bound to this original tree.
# Keep every canonical command/argument; avoid recompiling it on this diagnostic.
tool_anchor='    name=$1\n    shift\n    if [ "$installed" = 1 ]; then'
tool_reuse='    name=$1\n    shift\n    if [ "$name" = exact-android-tool ]; then\n        exec "$EXACT_PRODUCT_PROBE_CHECKPOINT/exact-android-tool" "$@"\n    fi\n    if [ "$installed" = 1 ]; then'
assert old.count(tool_anchor)==1
old=old.replace(tool_anchor,tool_reuse)
anchor='android_lock="$root/target/android/android-target.lock"'
assert old.count(anchor)==1
old=old.replace(anchor,(here/"native-build-hook.sh").read_text()+"\n"+anchor)
build.write_text(old)
subprocess.run(["bash","-n",str(build)],check=True)
print("Temporary probe harness staged; source index remains exact original tree.")
