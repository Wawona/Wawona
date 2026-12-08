//! iOS device substrate helpers (`cargo xtask setup-sdk` / `ios-staticlib`).
//!
//! Apple process entry, windows, and Metal layers live in the **Exact** host
//! (`cargo xtask tip ios` / `cargo xtask build ios`). Never rebuild an
//! objc2 / UIKit Rust host IPA here.
//!
//! Device link needs a **slim** arm64-ios C set for Smithay (libwayland,
//! libxkbcommon, pixman, epoll-shim). Sim `.a` files refuse device link.
//!
//! Local path: slim `.deps/iphoneos` (when present) + standalone
//! `iPhoneOS.sdk`. Product IPA: Exact tip. App Store CI: `ios-staticlib`
//! linked by Exact / Fastlane.

use crate::backend::SliceJson;
use crate::slices;
use crate::util::{cmd, have, output, root, run};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET: &str = "aarch64-apple-ios";
const SLICE: &str = "iphoneos";

fn default_sdk_root() -> PathBuf {
    if let Ok(p) = std::env::var("SDKROOT") {
        if Path::new(&p).join("usr/include").is_dir() || Path::new(&p).join("SDKSettings.plist").is_file() {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("IPHONEOS_SDK") {
        return PathBuf::from(p);
    }
    dirs_sdk_home().join("iPhoneOS.sdk")
}

fn dirs_sdk_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".ios-sdks")
}

fn ensure_rustup_target() -> Result<()> {
    let rustup = which_rustup()?;
    let out = Command::new(&rustup).args(["target", "list", "--installed"]).output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    if text.lines().any(|l| l.trim() == TARGET) {
        return Ok(());
    }
    eprintln!("ios-dev: installing rustup target {TARGET}");
    run(cmd(rustup).args(["target", "add", TARGET]))
}

fn which_rustup() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("RUSTUP") {
        return Ok(p.into());
    }
    let home = PathBuf::from(std::env::var("HOME")?).join(".cargo/bin/rustup");
    if home.is_file() {
        return Ok(home);
    }
    Ok("rustup".into())
}

/// Seed `$HOME/.ios-sdks/iPhoneOS.sdk` from a one-time SDK source.
pub fn setup_sdk() -> Result<()> {
    let dest = dirs_sdk_home().join("iPhoneOS.sdk");
    if dest.join("SDKSettings.plist").is_file() || dest.join("usr/include").is_dir() {
        eprintln!("ios-dev: SDK already present at {}", dest.display());
        return Ok(());
    }
    std::fs::create_dir_all(dirs_sdk_home())?;
    if let Ok(src) = std::env::var("IPHONEOS_SDK_SOURCE") {
        let src = PathBuf::from(src);
        eprintln!("ios-dev: copying SDK from IPHONEOS_SDK_SOURCE={}", src.display());
        run(cmd("ditto").arg(&src).arg(&dest))?;
        return Ok(());
    }
    let xcrun = Command::new("xcrun")
        .args(["--sdk", "iphoneos", "--show-sdk-path"])
        .output()
        .context("xcrun missing; set IPHONEOS_SDK_SOURCE to an iPhoneOS.sdk tree")?;
    if !xcrun.status.success() {
        bail!(
            "no standalone SDK at {} and xcrun iphoneos failed. Extract an iPhoneOS.sdk and set IPHONEOS_SDK_SOURCE, then re-run setup-sdk.",
            dest.display()
        );
    }
    let src = PathBuf::from(String::from_utf8_lossy(&xcrun.stdout).trim());
    eprintln!(
        "ios-dev: seeding standalone SDK (one-time) from {}\n  -> {}",
        src.display(),
        dest.display()
    );
    run(cmd("ditto").arg(&src).arg(&dest))?;
    eprintln!("ios-dev: SDK ready. Later builds use SDKROOT={} (no Xcode.app).", dest.display());
    Ok(())
}

fn deps_slice_name() -> String {
    std::env::var("WAWONA_IOS_DEPS_SLICE").unwrap_or_else(|_| SLICE.to_string())
}

fn require_deps_and_sdk() -> Result<(PathBuf, SliceJson, PathBuf)> {
    let root = root();
    let slice = deps_slice_name();
    let deps = root.join(".deps").join(&slice);
    let sdk = default_sdk_root();
    if !(sdk.join("SDKSettings.plist").is_file() || sdk.join("usr/include").is_dir()) {
        bail!(
            "standalone SDK missing at {}. Run: cargo xtask setup-sdk",
            sdk.display()
        );
    }
    if slice != SLICE {
        bail!(
            "WAWONA_IOS_DEPS_SLICE={slice} cannot produce a device archive. \
             Sim archives are built for iOS-simulator and refuse aarch64-apple-ios link. \
             Device builds need slim `{SLICE}` (libwayland, libxkbcommon, \
             pixman, epoll-shim). Do not publish the retired fat GHCR iphoneos slice \
             (ssh/waypipe/ffmpeg/fastfetch) and do not fall back to Nix."
        );
    }
    if !deps.join("slice.json").exists() {
        bail!(
            ".deps/{SLICE}/slice.json missing. Device staticlib needs the \
             **slim** arm64-ios Smithay substrate (libwayland, libxkbcommon, pixman, \
             epoll-shim, ffi, iland), not the old fat GHCR/Nix iphoneos world.\n\
             Run: `cargo xtask deps slim-iphoneos` (uses deps.lock sha256-local-* + \
             WAWONA_DEPS_MIRROR). Never `deps get --nix {SLICE}`. Never \
             `WAWONA_IOS_DEPS_SLICE=iphonesimulator` for a shippable device archive."
        );
    }
    let j = SliceJson::load(&deps)?;
    Ok((sdk, j, root))
}

fn cargo_ios(root: &Path, sdk: &Path, j: &SliceJson) -> Result<std::process::Command> {
    ensure_rustup_target()?;
    if root.join(".deps/src").is_dir() {
        let _ = crate::deps::link_path_crates(false);
    }
    let s = slices::get(SLICE)?;
    let tools = crate::tools::install(root)?;
    let mut c = cmd("cargo");
    c.current_dir(root);
    for (k, v) in &j.env {
        // Never export iOS SDKROOT into the cargo process: host proc-macros
        // would then link macOS objects against iPhoneOS.sdk. Device sysroot
        // goes in target flags only.
        if k == "SDKROOT" || k == "DEVELOPER_DIR" {
            continue;
        }
        c.env(k, v);
    }
    c.env_remove("SDKROOT");
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap_or_default());
    c.env("PATH", path)
        .env("PKG_CONFIG", tools.join("pkg-config"))
        .env("BINDGEN", tools.join("bindgen"))
        .env("PKG_CONFIG_PATH", j.pkgconfig_dirs.join(":"))
        .env("PKG_CONFIG_ALLOW_CROSS", "1")
        .env("IPHONEOS_DEPLOYMENT_TARGET", s.min_os);

    let u = TARGET.replace('-', "_");
    let upper = u.to_uppercase();
    let incs: String = j.include_dirs.iter().map(|d| format!(" -I{d}")).collect();
    let mut cflags = incs.clone();
    cflags += &format!(" -isysroot {}", sdk.display());
    let mut rustflags: String = j.lib_dirs.iter().map(|d| format!(" -L native={d}")).collect();
    for l in &j.link_libs {
        rustflags += &format!(" -l {l}");
    }
    // Staticlib only. Exact host supplies UIKit / Metal / Foundation.
    // Do not pull objc2 frameworks into the Rust product crate link line.
    rustflags += &format!(
        " -C link-arg=-arch -C link-arg=arm64 -C link-arg=-miphoneos-version-min={} \
         -C link-arg=-isysroot -C link-arg={}",
        s.min_os,
        sdk.display()
    );
    let cc = which_clang(sdk)?;
    c.env(format!("CC_{u}"), &cc)
        .env(format!("CARGO_TARGET_{upper}_LINKER"), &cc)
        .env(format!("CFLAGS_{u}"), cflags.trim())
        .env(format!("CARGO_TARGET_{upper}_RUSTFLAGS"), rustflags.trim())
        .env(
            format!("BINDGEN_EXTRA_CLANG_ARGS_{u}"),
            format!("--target=arm64-apple-ios{} -isysroot {}{incs}", s.min_os, sdk.display()),
        );
    Ok(c)
}

fn which_clang(_sdk: &Path) -> Result<PathBuf> {
    if let Ok(p) = std::env::var("CC") {
        return Ok(p.into());
    }
    if have("clang") {
        return Ok("clang".into());
    }
    if let Ok(p) = output(cmd("xcrun").args(["--sdk", "iphoneos", "-f", "clang"])) {
        let p = PathBuf::from(p.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    Ok("clang".into())
}

fn features_ios_lib(_s: &slices::Slice) -> String {
    // Compositor staticlib for Exact hosts. No objc2 / UIKit host binary.
    "smithay-protocols".into()
}

fn file_mtime(p: &Path) -> Result<std::time::SystemTime> {
    Ok(std::fs::metadata(p)?.modified()?)
}

/// Retired: objc2 Rust UIKit host IPA. Product IPA is Exact tip.
pub fn ios_dev() -> Result<()> {
    bail!(
        "cargo xtask ios-dev retired (no objc2 / Rust UIKit host).\n\
         Build the Exact iOS tip instead:\n\
           cargo xtask tip ios\n\
           cargo xtask build ios\n\
         Compositor archive only: cargo xtask ios-staticlib"
    )
}

/// Build `libwawona.a` for Exact / App Store CI hosts.
pub fn ios_staticlib() -> Result<()> {
    let (sdk, j, root) = require_deps_and_sdk()?;
    let s = slices::get(SLICE)?;
    let mut c = cargo_ios(&root, &sdk, &j)?;
    let lock = root.join("target/wawona-lock/Cargo.lock");
    let committed = root.join("Cargo.lock");
    if !lock.exists() || file_mtime(&committed)? > file_mtime(&lock)? {
        std::fs::create_dir_all(lock.parent().unwrap())?;
        std::fs::copy(&committed, &lock)?;
    }
    c.args([
        "rustc",
        "--release",
        "--lib",
        "--crate-type",
        "staticlib",
        "--target",
        TARGET,
        "--no-default-features",
        "--features",
        &features_ios_lib(s),
        "--config",
        &format!("resolver.lockfile-path={:?}", lock.to_string_lossy()),
    ]);
    let src = root.join(".deps/src");
    if src.is_dir() {
        for (key, package, dir) in crate::backend::patched_crates(&src)? {
            c.args([
                "--config",
                &format!("patch.crates-io.{key}.path={:?}", dir.to_string_lossy()),
            ])
            .args([
                "--config",
                &format!("patch.crates-io.{key}.package={package:?}"),
            ]);
        }
    }
    run(&mut c).context("ios-staticlib cargo rustc")?;
    let a = root.join("target").join(TARGET).join("release").join("libwawona.a");
    if !a.is_file() {
        bail!("missing {}", a.display());
    }
    eprintln!("ios-staticlib: {}", a.display());
    Ok(())
}
