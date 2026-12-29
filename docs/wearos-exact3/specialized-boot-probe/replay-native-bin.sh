#!/usr/bin/env bash
# Review candidate: replay the exact retained specialized product selection.
# Ordinary BIN uses only regular runtime/build dependencies. Never an APK.
set -euo pipefail
root=$(realpath "$1")
checkpoint=$(realpath "$2")
prior=$(realpath "$3")
prefix=$(realpath "$4")
out="$5"
test ! -e "$out"
mkdir -p "$out"
out=$(realpath "$out")
test "$(git -C "$root" write-tree)" = 4d4c6d36070de7399cb65ab62c7bd7c5dc3cb6b0
test -z "$(git -C "$root" diff --name-only)"
cmp "$prior/checkpoint.sha256" "$checkpoint/checkpoint.sha256"
cmp "$prior/stock-host-tree.txt" "$checkpoint/provenance/stock-host-tree.txt"
cmp "$prior/app.plan" "$checkpoint/host/assets/app.plan"
cmp "$prior/app.ibc" "$checkpoint/host/assets/app.ibc"
cmp "$prior/wear-platform-identity.patch" "$prefix/wear-platform-identity.patch"
(
 cd "$prior"
 sha256sum -c <<'EOF'
4ac0da5651befd4457a9f3141c6f796444375abfaf60f1a0d28e6477b8926f8d  core-links.rs
f06e79b5de9268934fe6ad8abe5fb65a05f1ef478092e0caa14fbada0a7d929d  canonical-rustflags.txt
ecfb72bda08e1663ae8f36f9a0d30cf8c42062c5d6dec69e7dcf657ebc8ef4e3  canonical-link-cfg.txt
8ca7fc62d20dea26fca236b5ad6a2ada90b148e64f49dfe908ba5f2e6c1aeb07  canonical-features.txt
64b1400488b5a28af1e5528aad32868751c08c928dc25ced36c67da5360c7298  canonical-selection.txt
025949116bbd4ab969049e8da55b9619c8016a05223b425d22357a230f117e85  plan-flags
d2682e527ec4293455fb8b74f54110572068fe0e90d233f6ddb0fffdf3f93732  app.plan
adfc4bb8619e279a8a9ce990a3fe6f408273d6ecc458ec5e2e5e9d58f03fa2d6  app.ibc
43505a6db9de1ef460fed6614c333746ce35dd47b4ea71e7f15433a41144ff6d  wear-platform-identity.patch
EOF
)
(
 cd "$prefix"
 sha256sum -c <<'EOF'
0f0be5667a55385cf2732ca9aaf1c572ea9535b1ff4eb8fe82eac4a450ab6654  exact_product_boot_probe.rs
37cb13f45678df539ed7d3fcfbb7d36568007d9fc556ac7090cc4ca0c134941c  example.rs
EOF
)
test "$(cat "$prior/canonical-selection.txt")" = 'has_page=0 has_ibc=1 abi=x86_64 profile=host-dev'
python3 - "$prior" <<'PY'
import pathlib,re,shlex,sys
p=pathlib.Path(sys.argv[1])
links=(p/"core-links.rs").read_text()
# Relocating the generated Rust expression may not change any referenced input.
assert not re.search(r'\b(?:include(?:_bytes|_str)?|env|option_env)!\s*\(',links)
assert not re.search(r'"/[^"\n]*"',links)
flags=shlex.split((p/"canonical-rustflags.txt").read_text())
extra=shlex.split((p/"canonical-link-cfg.txt").read_text())+shlex.split((p/"canonical-features.txt").read_text())
assert not any(x.startswith("/") or re.search(r'=(?:/|[A-Za-z]:\\)',x) for x in flags+extra)
assert "exact_core_product" in flags and "exact_page" not in flags
assert shlex.split((p/"canonical-features.txt").read_text())==["--features","app-modules","--features","ibex-carrier"]
print("retained core-links expression and flags are self-contained; exact product specialization recorded")
PY
cp "$prior"/{core-links.rs,canonical-rustflags.txt,canonical-link-cfg.txt,canonical-features.txt,canonical-selection.txt,plan-flags,app.plan,app.ibc,wear-platform-identity.patch} "$out/"
lib="$root/android/hybrid/src/lib.rs"
test ! -e "$root/android/hybrid/src/exact_product_boot_probe.rs"
printf '\n#[cfg(exact_product_boot_probe)]\n#[doc(hidden)]\npub mod exact_product_boot_probe;\n' >> "$lib"
cp "$prefix/exact_product_boot_probe.rs" "$root/android/hybrid/src/exact_product_boot_probe.rs"
# Minimal diagnostic target-kind correction: same entrypoint bytes, ordinary bin.
mkdir -p "$root/android/hybrid/src/bin"
test ! -e "$root/android/hybrid/src/bin/exact_wear_product_boot_probe.rs"
cp "$prefix/example.rs" "$root/android/hybrid/src/bin/exact_wear_product_boot_probe.rs"
rust_target=x86_64-linux-android
ndk="$ANDROID_HOME/ndk/29.0.14206865"
llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
clang="$llvm/x86_64-linux-android29-clang"
test -x "$clang" && test -x "$llvm/llvm-ar" && test -x "$llvm/llvm-nm"
grep -F 'Pkg.Revision = 29.0.14206865' "$ndk/source.properties"
grep -Fx 'minSdk=29' "$checkpoint/sdk-input-metadata/app.properties"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$clang"
export CC_x86_64_linux_android="$clang" AR_x86_64_linux_android="$llvm/llvm-ar"
export EXACT_CORE_LINKS="$out/core-links.rs" CARGO_TARGET_DIR="$out/cargo"
export RUSTFLAGS="$(cat "$out/canonical-rustflags.txt") --cfg exact_product_boot_probe"
read -r -a features <<< "$(cat "$out/canonical-features.txt")"
cd "$root"
cargo +1.100.1 metadata --locked --offline --format-version 1 --no-deps > "$out/native-bin-metadata.json"
python3 - "$out/native-bin-metadata.json" <<'PY'
import json, pathlib,sys
m=json.loads(pathlib.Path(sys.argv[1]).read_text())
p=next(p for p in m["packages"] if p["name"]=="exact-android")
ts=[t for t in p["targets"] if t["name"]=="exact_wear_product_boot_probe"]
assert len(ts)==1 and ts[0]["kind"]==["bin"],ts
assert ts[0]["src_path"].endswith("/android/hybrid/src/bin/exact_wear_product_boot_probe.rs")
for name in ("contract","exact-js-ibex-compile"):
 d=[d for d in p["dependencies"] if d["name"]==name]
 assert len(d)==1 and d[0]["kind"]=="dev",(name,d)
print("ordinary bin target; contract and exact-js-ibex-compile remain dev-only")
PY
cargo +1.100.1 tree --locked --offline -p exact-android --target "$rust_target" --edges normal,build "${features[@]}" > "$out/native-regular-deps.txt"
if grep -E '(^|[^[:alnum:]_-])(contract|exact-js-ibex-compile) v[0-9]' "$out/native-regular-deps.txt"; then echo "Host-only dev compiler entered runtime closure" >&2; exit 1; fi
for variant in baseline fixed; do
 if [ "$variant" = fixed ]; then
  git apply --cached --check "$out/wear-platform-identity.patch"
  git apply --check "$out/wear-platform-identity.patch"
  git apply --cached "$out/wear-platform-identity.patch"
  git apply "$out/wear-platform-identity.patch"
  test "$(git write-tree)" = c6e917380aa29140d4f900f40a2b0b53305cc1a6
 fi
 git write-tree > "$out/$variant-source-tree.txt"
 cargo +1.100.1 build --locked --offline --profile host-dev --config 'profile.host-dev.strip=false' -p exact-android "${features[@]}" --target "$rust_target" --bin exact_wear_product_boot_probe
 cp "$CARGO_TARGET_DIR/$rust_target/host-dev/exact_wear_product_boot_probe" "$out/probe-$variant"
 "$llvm/llvm-nm" --defined-only "$out/probe-$variant" > "$out/$variant-symbols.txt"
 ! grep -F Java_exact_android_PageNative_ "$out/$variant-symbols.txt"
done
(cd "$out" && sha256sum probe-baseline probe-fixed app.plan app.ibc core-links.rs > probe-inputs.sha256)
