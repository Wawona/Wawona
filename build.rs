fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rerun-if-changed=exact3-integration.toml");
        let manifest = std::fs::read_to_string("exact3-integration.toml").unwrap();
        let pins: Vec<_> = manifest.lines().filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "pinned_commit").then(|| value.trim().trim_matches('"'))
        }).collect();
        assert_eq!(pins.len(), 1, "expected one Exact revision");
        let pin = pins[0];
        assert!(pin.len() == 40 && pin.bytes().all(|b| b.is_ascii_hexdigit()));
        println!("cargo:rustc-env=WWN_EXACT_PIN={pin}");
        println!("cargo:rerun-if-env-changed=WWN_IOS_ORIGIN");
        let origin = std::env::var("WWN_IOS_ORIGIN").unwrap_or_default();
        assert!(origin.is_ascii() && !origin.contains(['\r', '\n']));
        println!("cargo:rustc-env=WWN_IOS_LINK_ORIGIN={origin}");
    }

    // UniFFI scaffolding is generated in-crate via uniffi::setup_scaffolding!
    // (see src/lib.rs). We deliberately do NOT call
    // uniffi_build::generate_scaffolding here: pulling uniffi_build into the
    // build-dependency graph makes crate2nix resolve uniffi_bindgen with a
    // different feature set than the `uniffi` (cli) normal dependency, which
    // produces two mismatched uniffi_bindgen rlibs and fails with E0460
    // ("found possibly newer version of crate uniffi_bindgen").

    // Soft-heal path crates when `.deps/src` already exists (same links as
    // `cargo xtask deps get src`). Does not download slices.
    soft_link_path_crates();

    // Track the real protocol source directory, including additions/removals.
    // Watching the retired nonexistent wlroots directory made every Cargo
    // invocation dirty and forced Wawona and consumers to recompile/relink.
    println!("cargo:rerun-if-changed=protocols/");
    println!("cargo:rerun-if-env-changed=WAWONA_BUILD_NUMBER");
    println!("cargo:rerun-if-changed=src/core/wayland/catalog.rs");
    println!("cargo:rerun-if-changed=src/core/wayland/protocol_proofs.rs");
    // Path crates waypipe/coreutils retired from product graph.

    // Fail closed at compile time when Functional catalog rows and
    // PROTOCOL_PROOF_OBLIGATIONS drift (mathematical-proof inventory).
    fail_if_protocol_proof_inventory_drifts();

    // Android cross-link fallback: force xkbcommon link args when pkg-config
    // metadata does not propagate to the final crate link step.
    println!("cargo:rerun-if-env-changed=WAWONA_ANDROID_XKBCOMMON_LIBDIR");
    if std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() == Some("android") {
        if let Ok(libdir) = std::env::var("WAWONA_ANDROID_XKBCOMMON_LIBDIR") {
            if !libdir.is_empty() {
                println!("cargo:rustc-link-search=native={libdir}");
            }
        }
        println!("cargo:rustc-link-lib=xkbcommon");
    }

    if std::env::var("WAWONA_NATIVE_SLICE").ok().as_deref() != Some("off") {
        emit_slice_link_search();
    }
}

/// Former path-crate soft-links for `./coreutils` / `./waypipe`. Both retired
/// from the product Cargo graph (host-Wayland compositor).
fn soft_link_path_crates() {}

include!("native_link.rs");

fn emit_slice_link_search() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let slice = match (os.as_str(), arch.as_str()) {
        ("macos", _) => "macosx",
        _ => return,
    };
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let json_path = std::env::var("WAWONA_SLICE_JSON")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| manifest.join(".deps").join(slice).join("slice.json"));
    println!("cargo:rerun-if-changed={}", json_path.display());
    let dyld_sidecar = json_path
        .parent()
        .map(|p| p.join("dyld_library_path"));
    if let Some(sidecar) = dyld_sidecar {
        println!("cargo:rerun-if-changed={}", sidecar.display());
    }
    let raw = match std::fs::read_to_string(&json_path) {
        Ok(raw) => raw,
        Err(_) => panic!(
            "native slice {} is missing.\n\
             Run: cargo xtask deps get {slice}\n\
             Tests: cargo xtask test macos -- <filter>",
            json_path.display()
        ),
    };
    let dirs = lib_dirs(&raw).unwrap_or_else(|e| panic!("native slice: {e}"));
    for dir in &dirs {
        let path = Path::new(dir);
        if let Some(bytes) = first_macho(path) {
            let found = macho_arch(&bytes).unwrap_or_else(|e| panic!("native slice {dir}: {e}"));
            require_arch(&arch, found).unwrap_or_else(|e| panic!("native slice {dir}: {e}"));
        }
        println!("cargo:rustc-link-search=native={dir}");
        println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    }
}

/// Parse Functional interfaces from catalog.rs and obligation interfaces from
/// protocol_proofs.rs. Panic (fail the build) if the sets differ.
fn fail_if_protocol_proof_inventory_drifts() {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let catalog = std::fs::read_to_string(manifest.join("src/core/wayland/catalog.rs"))
        .expect("read catalog.rs");
    let proofs = std::fs::read_to_string(manifest.join("src/core/wayland/protocol_proofs.rs"))
        .expect("read protocol_proofs.rs");

    let functional = functional_interfaces_from_catalog(&catalog);
    let mut obligations = BTreeSet::new();
    for line in proofs.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("interface: \"") {
            if let Some(end) = rest.find('"') {
                obligations.insert(rest[..end].to_string());
            }
        }
    }

    if functional != obligations {
        let missing: Vec<_> = functional.difference(&obligations).cloned().collect();
        let extra: Vec<_> = obligations.difference(&functional).cloned().collect();
        panic!(
            "protocol proof inventory drifted (fail closed).\n\
             Functional missing obligations: {missing:?}\n\
             Obligations not Functional: {extra:?}\n\
             Update src/core/wayland/protocol_proofs.rs and add Kani harnesses."
        );
    }
}

fn functional_interfaces_from_catalog(catalog: &str) -> std::collections::BTreeSet<String> {
    use std::collections::BTreeSet;
    let mut out = BTreeSet::new();
    let mut pos = 0;
    while let Some(rel) = catalog[pos..].find("cat!(") {
        let start = pos + rel;
        // Interface name is the first "..." after cat!(
        let after = &catalog[start + 5..];
        let Some(q0) = after.find('"') else {
            pos = start + 5;
            continue;
        };
        let name_start = start + 5 + q0 + 1;
        let Some(q1) = catalog[name_start..].find('"') else {
            pos = name_start;
            continue;
        };
        let name_end = name_start + q1;
        let name = &catalog[name_start..name_end];

        // Status is the first of Functional|Partial|Stub|Missing after the name.
        // Do not stop at ')' — module paths contain "(smithay …)".
        let tail = &catalog[name_end..];
        let window = &tail[..tail.len().min(1200)];
        let status = ["Functional", "Partial", "Stub", "Missing"]
            .iter()
            .filter_map(|s| window.find(s).map(|i| (i, *s)))
            .min_by_key(|(i, _)| *i)
            .map(|(_, s)| s);
        if status == Some("Functional") {
            out.insert(name.to_string());
        }
        pos = name_end + 1;
    }
    out
}
