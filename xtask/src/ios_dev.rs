//! Nix-free, zero-local-Xcode iOS device IPA (`cargo xtask ios-dev` /
//! `cargo xtask setup-sdk`).
//!
//! Remote-only product: compositor + own bridge. Not the retired fat
//! substrate (patched ssh / waypipe / fastfetch / wasm / VMs).
//!
//! Device link needs a **slim** arm64-ios C set for Smithay (libwayland,
//! libxkbcommon, pixman, epoll-shim). Sim `.a` files refuse device link.
//! Do **not** publish the old fat GHCR `iphoneos` slice to unblock this.
//!
//! Local path: slim `.deps/iphoneos` (when present) + standalone
//! `iPhoneOS.sdk` + `ldid` + zip IPA. App Store CI: `ios-staticlib` +
//! XcodeGen + Fastlane.

use crate::backend::SliceJson;
use crate::slices;
use crate::util::{cmd, have, output, read, root, run};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET: &str = "aarch64-apple-ios";
const APP_NAME: &str = "Wawona";
const BIN_NAME: &str = "wawona-ios";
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

fn version() -> Result<String> {
    Ok(read(root().join("VERSION"))?.trim().to_string())
}

fn ldid() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("LDID") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    let home = PathBuf::from(std::env::var("HOME")?);
    let candidates = [
        home.join(".vphone/src/vphone-cli/.build/vphone-cli.app/Contents/MacOS/ldid"),
        home.join(".vphone/src/vphone-cli/.tools/bin/ldid"),
        home.join(".local/bin/ldid"),
    ];
    let found = std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join("ldid")).find(|p| p.is_file()));
    found
        .or_else(|| candidates.into_iter().find(|p| p.is_file()))
        .context("ldid not found (install ldid-procursus or set LDID)")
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
            "WAWONA_IOS_DEPS_SLICE={slice} cannot produce a device IPA. \
             Sim archives are built for iOS-simulator and refuse aarch64-apple-ios link. \
             Remote-only device builds need slim `{SLICE}` (libwayland, libxkbcommon, \
             pixman, epoll-shim). Do not publish the retired fat GHCR iphoneos slice \
             (ssh/waypipe/ffmpeg/fastfetch) and do not fall back to Nix."
        );
    }
    if !deps.join("slice.json").exists() {
        bail!(
            ".deps/{SLICE}/slice.json missing. Remote-only device IPA needs the \
             **slim** arm64-ios Smithay substrate (libwayland, libxkbcommon, pixman, \
             epoll-shim, ffi, iland), not the old fat GHCR/Nix iphoneos world.\n\
             Run: `cargo xtask deps slim-iphoneos` (uses deps.lock sha256-local-* + \
             WAWONA_DEPS_MIRROR). Never `deps get --nix {SLICE}`. Never \
             `WAWONA_IOS_DEPS_SLICE=iphonesimulator` for a shippable device IPA."
        );
    }
    let j = SliceJson::load(&deps)?;
    Ok((sdk, j, root))
}

fn cargo_ios(root: &Path, sdk: &Path, j: &SliceJson) -> Result<std::process::Command> {
    ensure_rustup_target()?;
    // Remote-only: path crates are optional. Only link when present.
    if root.join(".deps/src").is_dir() {
        let _ = crate::deps::link_path_crates(false);
    }
    let s = slices::get(SLICE)?;
    let tools = crate::tools::install(root)?;
    let mut c = cmd("cargo");
    c.current_dir(root);
    for (k, v) in &j.env {
        // Never export iOS SDKROOT into the cargo process: host proc-macros
        // (const-random-macro, etc.) would then link macOS objects against
        // iPhoneOS.sdk libiconv and fail. Device sysroot goes in target flags only.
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
    rustflags += &format!(
        " -C link-arg=-arch -C link-arg=arm64 -C link-arg=-miphoneos-version-min={} \
         -C link-arg=-isysroot -C link-arg={} \
         -C link-arg=-framework -C link-arg=UIKit \
         -C link-arg=-framework -C link-arg=Foundation \
         -C link-arg=-framework -C link-arg=Metal \
         -C link-arg=-framework -C link-arg=QuartzCore \
         -C link-arg=-framework -C link-arg=IOSurface",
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
    // Prefer PATH / CC clang. Do not require Xcode.app for day-to-day ios-dev
    // after the standalone SDK is seeded (`setup-sdk`).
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

fn features_ios_host(_s: &slices::Slice) -> String {
    // Remote-only: UIKit/Metal host + Smithay protocols. No coreutils /
    // waypipe / wasm features. Patched optional software stays out.
    "smithay-protocols,ios-rust-host".into()
}

fn build_bin(sdk: &Path, j: &SliceJson, root: &Path) -> Result<PathBuf> {
    let s = slices::get(SLICE)?;
    let mut c = cargo_ios(root, sdk, j)?;
    let lock = root.join("target/wawona-lock/Cargo.lock");
    let committed = root.join("Cargo.lock");
    if !lock.exists() || file_mtime(&committed)? > file_mtime(&lock)? {
        std::fs::create_dir_all(lock.parent().unwrap())?;
        std::fs::copy(&committed, &lock)?;
    }
    c.args([
        "build",
        "--release",
        "--bin",
        BIN_NAME,
        "--target",
        TARGET,
        "--no-default-features",
        "--features",
        &features_ios_host(s),
        // Skip cdylib so the device bin is not forced through a second dylib
        // link pass (and so a sim-slice dogfood can still typecheck/link the bin).
        "--config",
        "lib.crate-type=[\"rlib\"]",
        "--config",
        &format!("resolver.lockfile-path={:?}", lock.to_string_lossy()),
    ]);
    // Path-crate patches (coreutils/waypipe) are optional. Remote-only
    // builds do not require them; skip when `.deps/src` is absent.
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
    run(&mut c).context("ios-dev cargo build")?;
    let bin = root.join("target").join(TARGET).join("release").join(BIN_NAME);
    if !bin.is_file() {
        bail!("missing {}", bin.display());
    }
    Ok(bin)
}

fn write_info_plist(app: &Path, version: &str, build: &str) -> Result<()> {
    let src = root().join("ios/Info.plist");
    let mut body = read(&src)?;
    body = body.replace("@PROJECT_VERSION@", version);
    body = body.replace("@PROJECT_VERSION_PATCH@", build);
    // The plist must advertise the floor the binary links at, or older
    // jailbroken devices refuse the IPA.
    let mut plist = plist::Value::from_reader_xml(body.as_bytes())?;
    plist
        .as_dictionary_mut()
        .context("ios/Info.plist is not a dictionary")?
        .insert("MinimumOSVersion".into(), slices::get(SLICE)?.min_os.into());
    plist.to_file_xml(app.join("Info.plist"))?;
    Ok(())
}

fn assemble_app(bin: &Path, version: &str) -> Result<PathBuf> {
    let stage = root().join("target/ios/Payload").join(format!("{APP_NAME}.app"));
    let _ = std::fs::remove_dir_all(stage.parent().unwrap());
    std::fs::create_dir_all(&stage)?;
    let exe = stage.join(APP_NAME);
    std::fs::copy(bin, &exe)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&exe)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&exe, perms)?;
    }
    let build = std::env::var("IOS_BUILD_NUMBER").unwrap_or_else(|_| "1".into());
    write_info_plist(&stage, version, &build)?;
    std::fs::write(stage.join("PkgInfo"), b"APPL????")?;
    Ok(stage)
}

fn ldid_sign(app: &Path) -> Result<()> {
    let ents = root().join("ios/entitlements.dev.plist");
    let mut s = std::ffi::OsString::from("-S");
    s.push(&ents);
    let ldid = ldid()?;
    let mut c = cmd(&ldid);
    // vphone-bundled ldid often links a Nix libplist that GC'd away. Point
    // DYLD at any live libplist-2*.dylib so signing still works without Nix.
    if let Some(dir) = libplist_dir() {
        let cur = std::env::var("DYLD_LIBRARY_PATH").unwrap_or_default();
        let path = if cur.is_empty() {
            dir.display().to_string()
        } else {
            format!("{}:{cur}", dir.display())
        };
        c.env("DYLD_LIBRARY_PATH", path);
    }
    run(c.arg(s).arg(app.join(APP_NAME)))?;
    let _ = std::fs::remove_dir_all(app.join("_CodeSignature"));
    Ok(())
}

fn libplist_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LIBPLIST_LIBDIR") {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Some(p);
        }
    }
    // Shallow shell glob only (never readdir the whole store).
    let out = Command::new("sh")
        .args([
            "-c",
            "ls -d /nix/store/*-libplist-*/lib/libplist-2.0.4.dylib 2>/dev/null | head -1",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() {
        return None;
    }
    PathBuf::from(p).parent().map(|d| d.to_path_buf())
}

fn zip_ipa(app: &Path, out: &Path) -> Result<()> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = app.file_name().unwrap().to_string_lossy().to_string();
    let mut z = zip::ZipWriter::new(std::fs::File::create(out)?);
    for e in walkdir::WalkDir::new(app).sort_by_file_name() {
        let e = e?;
        let rel = Path::new("Payload").join(&name).join(e.path().strip_prefix(app)?);
        let rel = rel.to_string_lossy();
        let meta = e.path().symlink_metadata()?;
        use std::os::unix::fs::PermissionsExt;
        let opts = zip::write::SimpleFileOptions::default().unix_permissions(meta.permissions().mode() & 0o777);
        if meta.file_type().is_symlink() {
            z.add_symlink(rel, std::fs::read_link(e.path())?.to_string_lossy(), opts)?;
        } else if meta.is_dir() {
            z.add_directory(rel, opts)?;
        } else {
            z.start_file(rel, opts)?;
            std::io::copy(&mut std::fs::File::open(e.path())?, &mut z)?;
        }
    }
    z.finish()?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// `cargo xtask ios-dev`: release arm64 IPA, ldid-signed, no xcodebuild.
pub fn ios_dev() -> Result<()> {
    let (sdk, j, root) = require_deps_and_sdk()?;
    let _ = ldid()?;
    let version = version()?;
    let bin = build_bin(&sdk, &j, &root)?;
    let app = assemble_app(&bin, &version)?;
    ldid_sign(&app)?;
    let out = root.join("target/ios").join(format!("{APP_NAME}-{version}-ios-dev.ipa"));
    zip_ipa(&app, &out)?;
    eprintln!("ios-dev: install with TrollStore / ideviceinstaller: {}", out.display());
    Ok(())
}

fn file_mtime(p: &Path) -> Result<std::time::SystemTime> {
    Ok(std::fs::metadata(p)?.modified()?)
}

/// Build `libwawona.a` for App Store CI (XcodeGen links `ios/shim.c`).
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
        &features_ios_host(s),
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
