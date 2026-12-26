#!/usr/bin/env bash
# Builds the actual app DataSource against the pinned Exact native-view driver.
set -euo pipefail
test "$#" = 3 || { echo "usage: $0 EXACT_ROOT PRODUCT_APP OUT"; exit 2; }
exact="$(realpath "$1")"; product="$(realpath "$2")"; out="$(realpath -m "$3")"
mkdir -p "$out"
stage="$(mktemp -d "$exact/apps/.wawona-native-product.XXXXXXXX")"
crate="$(mktemp -d)"
trap 'rm -rf -- "$stage" "$crate"' EXIT
cp -a "$product/." "$stage/"
# The driver returns just the actual executable and staged app path; use the
# original app's Contract for module resolution. Data crate compiled from the
# identical copy to satisfy its existing relative Exact workspace paths.
mkdir -p "$crate/src"
cat > "$crate/Cargo.toml" <<EOF
[package]
name = "wawona-asteroid-product-frame-driver"
version = "0.0.0"
edition = "2024"
publish = false
[workspace]
[features]
default = ["native-views"]
native-views = ["exact-asteroid/native-views"]
[dependencies]
exact-asteroid = { path = "$exact/host/asteroid" }
exact-plan = { path = "$exact/plan" }
contract = { path = "$exact/contract/cli" }
exact-data-seam = { path = "$exact/data/seam" }
wawona-data = { path = "$stage/data" }
serde_json = "1"
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(exact_native)'] }
EOF
cat > "$crate/src/main.rs" <<EOF
#[path = "$exact/host/asteroid/examples/native_pair_driver.rs"]
mod driver;
use exact_asteroid::{Answer,Calls,NativeViewRegistry};
use exact_data_seam::DataSource;
use exact_plan::Value;
struct ProductCalls(wawona_data::Wawona);
impl Calls for ProductCalls {
    fn call(&mut self,source:&str,args:&[Value],answer:Answer){
        let result=self.0.query(source,args);
        eprintln!("product data source {} -> {}",source,if result.is_ok(){"ok"}else{"refused"});
        answer.give(result.map_err(|error|format!("{error:?}")));
    }
}
fn main(){
    let mut registry=NativeViewRegistry::default();
    registry.register("local/wawona-present","local-s14-wawona-present-wayland-present").unwrap();
    driver::main_with_calls_and_native_views(ProductCalls(wawona_data::Wawona::default()),registry);
}
EOF
cp "$exact/Cargo.lock" "$crate/Cargo.lock"
export RUSTFLAGS="--cfg exact_native --cfg exact_scene_admission"
export CARGO_TARGET_DIR="$out/target"
# Head metadata is admitted only with the native scene catalogue and its
# actual DocumentTitle reader; prove the route and provider regression first.
(cd "$exact" && cargo +1.101.0 test --locked -p exact-asteroid --features native-views --lib native_views::tests) 2>&1 | tee "$out/native-scene-tests.log"
cargo +1.101.0 build --manifest-path "$crate/Cargo.toml" 2>&1 | tee "$out/build.log"
cp "$crate/Cargo.lock" "$out/driver-Cargo.lock"
sha256sum "$out/target/debug/wawona-asteroid-product-frame-driver" "$product/app.contract" "$product/data/src/lib.rs" "$product/modules/wawona-present/module.contract" > "$out/source-binary.sha256"
