fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let lib = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../xkb/lib");
        println!("cargo:rustc-link-search=native={}", lib.display());
        println!("cargo:rerun-if-changed={}", lib.join("xkbcommon.lib").display());
    }
}
