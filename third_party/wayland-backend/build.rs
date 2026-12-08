fn main() {
    println!("cargo:rustc-check-cfg=cfg(coverage)");
    println!("cargo:rustc-check-cfg=cfg(unstable_coverage)");

    // C log shims only when the optional `log` feature (and `cc`) are enabled.
    #[cfg(feature = "log")]
    {
        cc::Build::new().file("src/sys/client_impl/log_shim.c").compile("log_shim_client");
        println!("cargo:rerun-if-changed=src/sys/client_impl/log_shim.c");
        cc::Build::new().file("src/sys/server_impl/log_shim.c").compile("log_shim_server");
        println!("cargo:rerun-if-changed=src/sys/server_impl/log_shim.c");
    }
}
