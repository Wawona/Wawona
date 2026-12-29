#!/bin/bash
# Reuse Wawona's deterministic measurement host. Probe route semantics only.
set -euo pipefail
out=${1:?fresh output directory}
mkdir "$out"
out=$(cd "$out" && pwd -P)
tests="$PWD/apps/wawona-exact3/tests"
cd "${EXACT_ROOT:?pinned checkout}"
sed -n '/^export CARGO_TARGET_DIR=/,/^rustc /{ /^rustc /!p; }' "$tests/engine.sh" >"$out/build.sh"
source "$out/build.sh"
sed '/^fn press_label/,$d' "$tests/engine.rs" | sed 's/if ios { 390. } else { 1280. }/std::env::var("WIDTH").unwrap().parse().unwrap()/; s/Some("ios")/["ios","web","macos","android","linux"].into_iter().find(|h| *h == std::env::var("HOST").unwrap())/; s/engine.open("\/").expect("open"), "\/"/engine.open(\&route).expect("open"), route/; /let mut snap = Snapshot::default();/a\
    let route = std::env::var("ROUTE").unwrap();
' >"$out/check.rs"
cat >>"$out/check.rs" <<'RUST'
fn main() {
    let bytes=std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
    let (_, scene)=boot(exact_plan::Plan::decode(&bytes).unwrap(), true);
    let route = std::env::var("ROUTE").unwrap();
    let (entry, _) = scene.entries().iter().find(|(e,s)| e.node!=0 && s==&route).unwrap();
    println!("{} {} presentation={} modal={}",std::env::var("HOST").unwrap(),route,entry.presentation,entry.modal_group!=0);
}
RUST
rustc --edition=2021 "${flags[@]}" "$out/check.rs" -o "$out/check"
for plan in "${@:2}"; do
  for width in 390 1280; do
    echo "width=$width"
    export WIDTH=$width
    for host in ios web macos android linux; do
      for route in /add /m/north; do
        HOST=$host ROUTE=$route "$out/check" "$plan"
      done
    done
  done
done
