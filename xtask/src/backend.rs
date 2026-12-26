//! `cargo xtask backend <slice>`: build libwawona for one slice into
//! `.build/backend/<slice>` (lib/, uniffi/{swift,kotlin}/).
//!
//! The C libraries come from `.deps/<slice>/slice.json`, the patched path
//! crates from `.deps/src`. The committed Cargo.lock pins every crate; the
//! build resolves against a copy so the `[patch]` entries for the patched
//! crates never rewrite it.

use crate::slices::{self, Slice};
use crate::util::*;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
pub struct SliceJson {
    #[serde(default)]
    pub include_dirs: Vec<String>,
    #[serde(default)]
    pub lib_dirs: Vec<String>,
    #[serde(default)]
    pub pkgconfig_dirs: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub link_libs: Vec<String>,
    #[serde(default)]
    pub target_triple: Option<String>,
}

impl SliceJson {
    pub fn load(dir: &Path) -> Result<Self> {
        let raw = read(dir.join("slice.json"))?;
        let raw = raw.replace("@SLICE@", &dir.to_string_lossy());
        Ok(serde_json::from_str(&raw)?)
    }
}

#[derive(clap::Args)]
pub struct Args {
    pub slice: String,
    /// dev or release; default from Xcode's CONFIGURATION, else dev for
    /// simulators and macOS and release for devices.
    #[arg(long)]
    pub profile: Option<String>,
    /// Output directory; default .build/backend/<slice>.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

pub fn main(a: Args) -> Result<()> {
    let s = slices::get(&a.slice)?;
    let root = root();
    let deps = root.join(".deps").join(slices::deps_name(s.name));
    let src = root.join(".deps/src");
    // Android's product graph no longer uses the exported waypipe path crate.
    // Its pinned Cargo.lock and committed third_party patch are source closure.
    // Do not require a retired waypipe tree or overlay stale source slices.
    let required_dirs = if s.android_abi().is_some() { vec![&deps] } else { vec![&deps, &src] };
    for d in required_dirs {
        let need = if d == &src { "waypipe" } else { "slice.json" };
        if !d.join(need).exists() {
            bail!(
                "{}/{} is missing. Run: cargo xtask deps get {}",
                d.display(),
                need,
                slices::deps_name(s.name)
            );
        }
    }
    if s.android_abi().is_some() {
        ensure_android_terminal_abi(&root)?;
    }
    let j = SliceJson::load(&deps)?;
    if s.android_abi() == Some(slices::AndroidAbi::X86_64)
        && j.target_triple.as_deref() != Some(s.triple)
    {
        bail!("x86_64 dependency slice target metadata mismatch; rebuild android-x86_64 from pinned recipes");
    }
    let profile = a.profile.unwrap_or_else(|| match std::env::var("CONFIGURATION").as_deref() {
        Ok("Release") => "release".into(),
        Ok(_) => "dev".into(),
        Err(_) if s.apple.as_ref().is_some_and(|x| !x.simulator) && s.name != "macosx" => "release".into(),
        Err(_) => "dev".into(),
    });
    let min = s.min_os;
    let out = a.out.unwrap_or_else(|| root.join(".build/backend").join(s.name));

    crate::deps::link_path_crates(s.android_abi().is_some())?;

    let triple = if s.name == "linux" { host_triple()? } else { s.triple.to_string() };
    let u = triple.replace('-', "_");
    let upper = u.to_uppercase();
    let tools = crate::tools::install(&root)?;
    let mut c = cmd("cargo");
    c.current_dir(&root);
    for (k, v) in &j.env {
        c.env(k, v);
    }
    c.env("PATH", prepend_path(&tools))
        .env("PKG_CONFIG", tools.join("pkg-config"))
        .env("BINDGEN", tools.join("bindgen"))
        .env("PKG_CONFIG_PATH", j.pkgconfig_dirs.join(":"))
        .env("PKG_CONFIG_ALLOW_CROSS", "1");
    let incs: String = j.include_dirs.iter().map(|d| format!(" -I{d}")).collect();
    let mut cflags = incs.clone();
    let mut rustflags: String = j.lib_dirs.iter().map(|d| format!(" -L native={d}")).collect();
    for l in &j.link_libs {
        rustflags += &format!(" -l {l}");
    }

    if let Some(apple) = &s.apple {
        // Xcode's SDKs and clang. A build phase exports the SDK it builds
        // for (and DEVELOPER_DIR); cc-rs passes those to xcrun.
        for k in ["SDKROOT", "DEVELOPER_DIR", "IPHONEOS_DEPLOYMENT_TARGET", "MACOSX_DEPLOYMENT_TARGET"] {
            c.env_remove(k);
        }
        let sdkroot = output(cmd("xcrun").args(["--sdk", apple.sdk, "--show-sdk-path"]))?;
        let cc = output(cmd("xcrun").args(["--sdk", apple.sdk, "-f", "clang"]))?;
        let target = format!("{}{min}{}", apple.clang, if apple.simulator { "-simulator" } else { "" });
        cflags += &format!(" -isysroot {sdkroot}");
        rustflags += &format!(" -C link-arg=-target -C link-arg={target} -C link-arg=-isysroot -C link-arg={sdkroot}");
        c.env(apple.deploy_var, min)
            .env(format!("CC_{u}"), &cc)
            .env(format!("CARGO_TARGET_{upper}_LINKER"), &cc)
            .env(format!("BINDGEN_EXTRA_CLANG_ARGS_{u}"), format!("--target={target} -isysroot {sdkroot}{incs}"))
            .env("LIBCLANG_PATH", xcode_libclang()?);
    } else if s.android_abi().is_some() {
        let llvm = android_ndk_llvm(&root)?;
        let bin = llvm.join("bin");
        let cc = bin.join(format!("{triple}{min}-clang"));
        if s.android_abi() == Some(slices::AndroidAbi::X86_64) {
            // Metadata or path names cannot establish native ABI. Check every
            // actual C static-archive member before linking the Rust core.
            let mut archives = 0usize;
            for dir in &j.lib_dirs {
                for entry in std::fs::read_dir(dir)? {
                    let entry = entry?;
                    let path = entry.path();
                    if path.extension().is_none_or(|ext| ext != "a") { continue; }
                    let headers = output(cmd(bin.join("llvm-readelf")).arg("-h").arg(&path))?;
                    let machines: Vec<_> = headers.lines().filter_map(|l| l.trim().strip_prefix("Machine:").map(str::trim)).collect();
                    if machines.is_empty() || machines.iter().any(|m| *m != "Advanced Micro Devices X86-64") {
                        bail!("dependency archive {} contains wrong/unknown ELF machine", path.display());
                    }
                    archives += 1;
                }
            }
            if archives == 0 { bail!("x86_64 dependency slice contains no native static archive"); }
        }
        // libclang, unlike the clang driver, does not find the NDK sysroot.
        let sysroot = llvm.join("sysroot");
        c.env(format!("CC_{u}"), &cc)
            .env(format!("CXX_{u}"), bin.join(format!("{triple}{min}-clang++")))
            .env(format!("AR_{u}"), bin.join("llvm-ar"))
            .env(format!("CARGO_TARGET_{upper}_LINKER"), &cc)
            .env(
                "BINDGEN_EXTRA_CLANG_ARGS",
                format!("--target={triple}{min} --sysroot={}{incs}", sysroot.display()),
            )
            .env("LIBCLANG_PATH", llvm.join("lib"));
        cflags += " -fPIC";
        if s.android_abi() == Some(slices::AndroidAbi::X86_64) {
            rustflags += " -C link-arg=-Wl,-z,max-page-size=16384";
        }
    } else {
        c.env("BINDGEN_EXTRA_CLANG_ARGS", incs.trim());
    }
    c.env(format!("CFLAGS_{u}"), cflags.trim()).env(format!("CARGO_TARGET_{upper}_RUSTFLAGS"), rustflags.trim());

    // Resolve against a copy of the lockfile, refreshed when the committed
    // one changes, so the patches below never touch it.
    let committed = root.join("Cargo.lock");
    let input_proof = std::env::var("WAWONA_ANDROID_LOCAL_SHM_INPUT_PROOF").as_deref() == Ok("1");
    if input_proof && (s.android_abi() != Some(slices::AndroidAbi::X86_64)
        || std::env::var("WAWONA_ANDROID_LOCAL_SHM_PROOF").as_deref() != Ok("1")) {
        bail!("explicit input proof requires native Android x86_64 local SHM proof");
    }
    let lock = if s.android_abi() == Some(slices::AndroidAbi::X86_64) {
        use sha2::{Digest, Sha256};
        let dir = root.join(if input_proof { "target/wawona-lock/android-x86_64-touch-proof" } else { "target/wawona-lock/android-x86_64" });
        let lock = dir.join("Cargo.lock");
        let stamp = dir.join("source.sha256");
        let source = format!("{:x}", Sha256::digest(std::fs::read(&committed)?));
        if !lock.exists() || std::fs::read_to_string(&stamp).ok().as_deref() != Some(source.as_str()) {
            std::fs::create_dir_all(&dir)?;
            std::fs::copy(&committed, &lock)?;
            std::fs::write(&stamp, source)?;
        }
        lock
    } else {
        let lock = root.join("target/wawona-lock/Cargo.lock");
        if !lock.exists() || mtime(&committed)? > mtime(&lock)? {
            std::fs::create_dir_all(lock.parent().unwrap())?;
            std::fs::copy(&committed, &lock)?;
        }
        lock
    };
    let mut features = s.features.join(" ");
    if std::env::var("WAWONA_ANDROID_LOCAL_SHM_PROOF").as_deref() == Ok("1") {
        if s.android_abi().is_none() { bail!("local SHM proof is only admitted for Android native slices"); }
        features.push_str(" android-local-shm-proof");
    }
    if input_proof { features.push_str(" android-local-shm-input-proof"); }
    c.args(["rustc", "--lib", "--crate-type", if s.cdylib { "staticlib,cdylib" } else { "staticlib" }])
        .args(["--target", &triple, "--profile", &profile, "--no-default-features"])
        .args(["--features", &features])
        .args(["--config", &format!("resolver.lockfile-path={:?}", lock.to_string_lossy())]);
    let patches = if input_proof {
        use sha2::{Digest, Sha256};
        let path = std::fs::canonicalize(std::env::var_os("WAWONA_ANDROID_PROOF_SMITHAY_SOURCE")
            .context("input proof requires the verified common Smithay source bootstrap")?)?;
        let touch = std::fs::read(path.join("src/input/touch/mod.rs"))?;
        if format!("{:x}", Sha256::digest(touch)) != "c11deb982f3794775c03170e04650d04a500d3ddba78db2d588f88e61cd7f1b5" {
            bail!("input proof requires the exact patched common Smithay touch source");
        }
        vec![("smithay".to_owned(), "smithay".to_owned(), path)]
    } else if s.android_abi().is_some() { Vec::new() } else { patched_crates(&src)? };
    for (key, package, dir) in patches {
        c.args(["--config", &format!("patch.crates-io.{key}.path={:?}", dir.to_string_lossy())])
            .args(["--config", &format!("patch.crates-io.{key}.package={package:?}")]);
    }
    run(&mut c).context("backend build")?;

    stage(s, &root, &triple, &profile, &out, &tools)
}

/// `wawona-macos-compositor-host` for host-Wayland proofs (same slice env as backend).
pub fn build_macos_compositor_host(root: &Path) -> Result<PathBuf> {
    let triple = slices::get("macosx")?.triple.to_string();
    let mut c = macosx_host_cargo(root, &["build", "--bin", "wawona-macos-compositor-host", "--profile", "dev"], &[])?;
    run(&mut c).context("build wawona-macos-compositor-host")?;
    Ok(root
        .join("target")
        .join(triple)
        .join("debug")
        .join("wawona-macos-compositor-host"))
}

/// Host `cargo <sub> --target <macosx> ... [-- <trailing>]` with the
/// `.deps/macosx` slice env (pkg-config, include and lib dirs, patched
/// crates, unmodified Cargo.lock). Host-built tests need the slice's
/// libwayland; there is no system pkg-config.
pub fn macosx_host_cargo(root: &Path, sub: &[&str], trailing: &[&str]) -> Result<std::process::Command> {
    let s = slices::get("macosx")?;
    let deps = root.join(".deps").join(s.name);
    let src = root.join(".deps/src");
    if !deps.join("slice.json").exists() || !src.join("waypipe").exists() {
        bail!("macosx deps missing; run: cargo xtask deps get macosx");
    }
    let raw_slice = std::fs::read_to_string(deps.join("slice.json"))?;
    let link_dirs = crate::native_link::lib_dirs(&raw_slice).map_err(|e| anyhow::anyhow!(e))?;
    let j = SliceJson::load(&deps)?;
    let min = s.min_os;
    crate::deps::link_path_crates(false)?;
    let triple = s.triple.to_string();
    let u = triple.replace('-', "_");
    let upper = u.to_uppercase();
    let tools = crate::tools::install(root)?;
    let mut c = cmd("cargo");
    c.current_dir(root);
    for (k, v) in &j.env {
        c.env(k, v);
    }
    let incs: String = j.include_dirs.iter().map(|d| format!(" -I{d}")).collect();
    let mut rustflags: String = link_dirs.iter().map(|d| format!(" -L native={d}")).collect();
    for l in &j.link_libs {
        rustflags += &format!(" -l {l}");
    }
    let mut cflags = incs.clone();
    c.env("PATH", prepend_path(&tools))
        .env("PKG_CONFIG", tools.join("pkg-config"))
        .env("BINDGEN", tools.join("bindgen"))
        .env("PKG_CONFIG_PATH", j.pkgconfig_dirs.join(":"))
        .env("PKG_CONFIG_ALLOW_CROSS", "1");
    if let Some(apple) = &s.apple {
        for k in ["SDKROOT", "DEVELOPER_DIR", "IPHONEOS_DEPLOYMENT_TARGET", "MACOSX_DEPLOYMENT_TARGET"] {
            c.env_remove(k);
        }
        let sdkroot = output(cmd("xcrun").args(["--sdk", apple.sdk, "--show-sdk-path"]))?;
        let cc = output(cmd("xcrun").args(["--sdk", apple.sdk, "-f", "clang"]))?;
        let target = format!("{}{min}{}", apple.clang, if apple.simulator { "-simulator" } else { "" });
        cflags += &format!(" -isysroot {sdkroot}");
        rustflags += &format!(" -C link-arg=-target -C link-arg={target} -C link-arg=-isysroot -C link-arg={sdkroot}");
        c.env(apple.deploy_var, min)
            .env(format!("CC_{u}"), &cc)
            .env(format!("CARGO_TARGET_{upper}_LINKER"), &cc)
            .env(format!("BINDGEN_EXTRA_CLANG_ARGS_{u}"), format!("--target={target} -isysroot {sdkroot}{incs}"))
            .env("LIBCLANG_PATH", xcode_libclang()?);
    }
    c.env(format!("CFLAGS_{u}"), cflags.trim()).env(format!("CARGO_TARGET_{upper}_RUSTFLAGS"), rustflags.trim());
    let lock = root.join("target/wawona-lock/Cargo.lock");
    let committed = root.join("Cargo.lock");
    if !lock.exists() || mtime(&committed)? > mtime(&lock)? {
        std::fs::create_dir_all(lock.parent().unwrap())?;
        std::fs::copy(&committed, &lock)?;
    }
    c.args(sub)
        .args(["--target", &triple, "--no-default-features"])
        .args(["--features", &s.features.join(" ")])
        .args(["--config", &format!("resolver.lockfile-path={:?}", lock.to_string_lossy())]);
    for (key, package, dir) in patched_crates(&src)? {
        c.args(["--config", &format!("patch.crates-io.{key}.path={:?}", dir.to_string_lossy())])
            .args(["--config", &format!("patch.crates-io.{key}.package={package:?}")]);
    }
    if !trailing.is_empty() {
        c.arg("--").args(trailing);
    }
    Ok(c)
}

/// `cargo xtask test macos -- <cargo test args>`.
/// Uses `macosx_host_cargo` (slice pkg-config, `-L`, SDK, triple). Not a second resolver.
pub fn host_cargo_test(cargo_args: &[String]) -> Result<()> {
    let root = crate::util::root();
    let s = slices::get("macosx")?;
    let arch = s.triple.split('-').next().unwrap_or("");
    let deps = root.join(".deps").join(s.name);
    let raw = std::fs::read_to_string(deps.join("slice.json")).with_context(|| {
        format!(
            "{} is missing. Run: cargo xtask deps get macosx",
            deps.join("slice.json").display()
        )
    })?;
    let dirs = crate::native_link::lib_dirs(&raw).map_err(|e| anyhow::anyhow!(e))?;
    for dir in &dirs {
        if let Some(bytes) = crate::native_link::first_macho(Path::new(dir)) {
            let found = crate::native_link::macho_arch(&bytes).map_err(|e| anyhow::anyhow!("{dir}: {e}"))?;
            crate::native_link::require_arch(arch, found).map_err(|e| anyhow::anyhow!("{dir}: {e}"))?;
        }
    }
    let split = cargo_args.iter().position(|a| a == "--");
    let (front, back) = match split {
        Some(i) => (&cargo_args[..i], &cargo_args[i + 1..]),
        None => (cargo_args, &[][..]),
    };
    let mut sub = vec!["test".to_string()];
    let scoped = front.iter().any(|a| a == "-p" || a == "--package" || a == "--workspace" || a == "--manifest-path");
    if !scoped {
        sub.push("-p".into());
        sub.push("wawona".into());
    }
    sub.extend(front.iter().cloned());
    let sub_ref: Vec<&str> = sub.iter().map(String::as_str).collect();
    let back_ref: Vec<&str> = back.iter().map(String::as_str).collect();
    let mut c = macosx_host_cargo(&root, &sub_ref, &back_ref)?;
    if std::env::var_os("CARGO_BUILD_JOBS").is_none() {
        c.env("CARGO_BUILD_JOBS", "4");
    }
    c.env("DYLD_LIBRARY_PATH", macosx_dyld_library_path(&root)?);
    crate::util::run(&mut c)
}

/// Colon-separated `.deps/macosx` lib dirs for `DYLD_LIBRARY_PATH` when running
/// cargo-built binaries that link the slice dylibs.
pub fn macosx_dyld_library_path(root: &Path) -> Result<String> {
    let deps = root.join(".deps/macosx");
    let raw = read(deps.join("slice.json")).with_context(|| {
        format!(
            "{} is missing. Run: cargo xtask deps get macosx",
            deps.join("slice.json").display()
        )
    })?;
    let base = crate::native_link::dyld_library_path(&raw).map_err(|e| anyhow::anyhow!(e))?;
    Ok(match std::env::var("DYLD_LIBRARY_PATH") {
        Ok(extra) if !extra.trim().is_empty() => format!("{base}:{extra}"),
        _ => base,
    })
}

fn xkb_database_complete(path: &Path) -> bool {
    for sub in ["rules", "symbols", "keycodes", "types"] {
        if !path.join(sub).is_dir() {
            return false;
        }
    }
    let evdev = path.join("rules/evdev");
    let text = std::fs::read_to_string(evdev).unwrap_or_default();
    !text.trim().is_empty() && text.lines().any(|line| line.starts_with('!'))
}

/// Bundled `xkeyboard-config` rules tree for cargo-built macOS compositor binaries.
///
/// The historical `.deps/macosx` slice is migration debt until Ports publishes
/// the pinned database. A rules-only directory is not a database.
pub fn macosx_xkb_config_root(root: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        root.join(".deps/macosx/bundle/Resources/share/X11/xkb"),
        root.join(
            ".deps/macosx/store/5kmwkmc9rzs24qnnarzkcicq1f4yvkf0-xkeyboard-config-2.48/share/X11/xkb",
        ),
    ];
    let store = root.join(".deps/macosx/store");
    if let Ok(entries) = std::fs::read_dir(store) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.contains("xkeyboard-config") {
                continue;
            }
            for sub in ["share/xkeyboard-config-2", "etc/xkeyboard-config-2"] {
                candidates.push(entry.path().join(sub));
            }
        }
    }
    candidates.into_iter().find(|p| xkb_database_complete(p))
}

/// The crates `.deps/src/crates/<name>-<version>` patches, as
/// (`[patch.crates-io]` key, package, path). One key per directory lets two
/// versions of one crate both be patched.
pub fn patched_crates(src: &Path) -> Result<Vec<(String, String, PathBuf)>> {
    let dir = src.join("crates");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let manifest = src
        .parent()
        .and_then(|p| p.parent())
        .map(|root| root.join("Cargo.toml"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut in_patch = false;
    let mut workspace_packages = std::collections::HashSet::new();
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_patch = t == "[patch.crates-io]";
            continue;
        }
        if in_patch {
            if let Some((key, _)) = t.split_once('=') {
                workspace_packages.insert(key.trim().to_string());
            }
        }
    }
    let mut v = Vec::new();
    for e in std::fs::read_dir(&dir)? {
        let e = e?;
        let n = e.file_name().to_string_lossy().into_owned();
        let Some((name, _)) = n.rsplit_once('-') else { continue };
        // The workspace [patch.crates-io] entry is the product patch.
        // A second CLI patch of the same crate and version is a cargo error.
        if workspace_packages.contains(name) {
            continue;
        }
        v.push((n.replace(['.', '-'], "_"), name.to_string(), e.path()));
    }
    v.sort();
    Ok(v)
}

fn stage(s: &Slice, root: &Path, triple: &str, profile: &str, out: &Path, tools: &Path) -> Result<()> {
    let built = root.join("target").join(triple).join(if profile == "dev" { "debug" } else { profile });
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out.join("lib"))?;
    std::fs::copy(built.join("libwawona.a"), out.join("lib/libwawona.a"))?;
    let mut lib = out.join("lib/libwawona.a");
    if built.join("libwawona.dylib").exists() {
        lib = out.join("lib/libwawona.dylib");
        std::fs::copy(built.join("libwawona.dylib"), &lib)?;
    }
    if built.join("libwawona.so").exists() {
        lib = out.join("lib/libwawona_core.so");
        std::fs::copy(built.join("libwawona.so"), &lib)?;
    }
    // Only the Apple apps import UniFFI; Android talks JNI (android_jni.c).
    let langs: &[&str] = if s.apple.is_some() { &["swift"] } else { &[] };
    for lang in langs {
        run(cmd(tools.join("uniffi-bindgen"))
            .args(["generate", "--library"])
            .arg(&lib)
            .args(["--language", lang, "--out-dir"])
            .arg(out.join("uniffi").join(lang)))
        .with_context(|| format!("uniffi {lang} bindings"))?;
    }
    if let Some(abi) = s.android_abi() {
        // Stage exactly one ABI, not a relabeled or mixed native library.
        if !built.join("libwawona.so").is_file() {
            bail!("Android backend did not produce a shared library at {}", built.join("libwawona.so").display());
        }
        abi.validate_shared(&std::fs::read(&lib)?)?;
        let abi_dir = out.join("jniLibs").join(abi.apk_abi());
        std::fs::create_dir_all(&abi_dir)?;
        std::fs::copy(&lib, abi_dir.join("libwawona.so"))?;
    } else if s.apple.is_some() {
        // WawonaModel imports the bindings from .deps/uniffi.
        symlink(out.join("uniffi/swift"), root.join(".deps/uniffi"))?;
    }
    eprintln!("Built {}", out.display());
    Ok(())
}

fn mtime(p: &Path) -> Result<std::time::SystemTime> {
    Ok(std::fs::metadata(p)?.modified()?)
}

fn prepend_path(dir: &Path) -> String {
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())
}

fn host_triple() -> Result<String> {
    let v = output(cmd("rustc").arg("-vV"))?;
    v.lines().find_map(|l| l.strip_prefix("host: ")).map(str::to_string).context("rustc host")
}

fn xcode_libclang() -> Result<PathBuf> {
    let dev = output(cmd("xcode-select").arg("-p"))?;
    Ok(Path::new(&dev).join("Toolchains/XcodeDefault.xctoolchain/usr/lib"))
}

/// NDK from ANDROID_NDK_VERSION, Exact's Android host, or toolchain.toml.
pub fn android_ndk(root: &Path) -> Result<PathBuf> {
    let ver = ndk_version_pin(root)?;
    let sdk = android_sdk()?;
    let ndk = sdk.join("ndk").join(&ver);
    if !ndk.exists() {
        bail!("NDK {ver} is missing. Install it from Android Studio (SDK Manager, SDK Tools, NDK) or: sdkmanager \"ndk;{ver}\"");
    }
    Ok(ndk)
}

/// The compositor no longer ships a terminal, but existing C/UniFFI symbols
/// still use two ABI files committed as links to the external source slice.
/// Retrieve only those actual source files by immutable revision and hash;
/// do not make Android depend on the retired waypipe / terminal engine bundle.
fn ensure_android_terminal_abi(root: &Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    const REV: &str = "607f3f12acdc910726e4d852207d034510207cd7";
    const FILES: &[(&str, &str)] = &[
        ("cell.rs", "c62b19123d2dd237751a6e486954619557e77ba007a3f35a89be15e0b1fbbb1a"),
        ("ffi_surface.rs", "81d927ee9bca068ce8cfcc5e7f652bd1670f852d605504820bb8fb567f245267"),
    ];
    let out = root.join(".deps/src/terminal/src");
    std::fs::create_dir_all(&out)?;
    for (file, expected) in FILES {
        let path = out.join(file);
        if path.exists() {
            let bytes = std::fs::read(&path)?;
            if format!("{:x}", Sha256::digest(&bytes)) != *expected {
                bail!("{} is not the pinned Android ABI source at Terminal {REV}; use a clean build workspace", path.display());
            }
            continue;
        }
        let url = format!("https://raw.githubusercontent.com/Wawona/Terminal/{REV}/src/{file}");
        let bytes = ureq::get(&url).call().with_context(|| format!("GET {url}"))?
            .into_body().read_to_vec()?;
        if format!("{:x}", Sha256::digest(&bytes)) != *expected {
            bail!("Android ABI source checksum mismatch for {url}");
        }
        std::fs::write(&path, bytes)?;
    }
    Ok(())
}

/// The pinned NDK ships host-specific binaries. A Linux runner must never
/// attempt to execute the Darwin LLVM toolchain (or silently select host cc).
pub fn android_ndk_llvm(root: &Path) -> Result<PathBuf> {
    let host = android_ndk_host(std::env::consts::OS, std::env::consts::ARCH)?;
    let llvm = android_ndk(root)?.join("toolchains/llvm/prebuilt").join(host);
    if !llvm.join("bin/clang").is_file() || !llvm.join("sysroot").is_dir() {
        bail!("NDK host toolchain incomplete: {}", llvm.display());
    }
    Ok(llvm)
}

fn android_ndk_host(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("linux-x86_64"),
        ("macos", "x86_64" | "aarch64") => Ok("darwin-x86_64"),
        _ => bail!("Android NDK host not configured: {os}/{arch}"),
    }
}

#[cfg(test)]
mod android_ndk_tests {
    use super::android_ndk_host;
    #[test]
    fn resolve_only_supported_host_toolchains() {
        assert_eq!(android_ndk_host("linux", "x86_64").unwrap(), "linux-x86_64");
        assert_eq!(android_ndk_host("macos", "aarch64").unwrap(), "darwin-x86_64");
        assert!(android_ndk_host("linux", "aarch64").is_err());
        assert!(android_ndk_host("windows", "x86_64").is_err());
    }
}

fn ndk_version_pin(root: &Path) -> Result<String> {
    if let Ok(v) = std::env::var("ANDROID_NDK_VERSION") {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    let re = regex::Regex::new(r#"ndkVersion\s*=\s*"([^"]+)""#)?;
    let candidates = [
        root.parent().unwrap().join("exact/host/android/app/build.gradle.kts"),
        root.join("../exact/host/android/app/build.gradle.kts"),
    ];
    for p in candidates {
        if let Ok(gradle) = read(&p) {
            if let Some(c) = re.captures(&gradle) {
                return Ok(c[1].to_string());
            }
        }
    }
    Ok(crate::toolchain::load()?.android.ndk)
}

pub fn android_sdk() -> Result<PathBuf> {
    for k in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                return Ok(v.into());
            }
        }
    }
    let home = std::env::var("HOME")?;
    let p = Path::new(&home).join("Library/Android/sdk");
    if p.exists() {
        return Ok(p);
    }
    bail!("Android SDK not found: set ANDROID_HOME or install Android Studio")
}
