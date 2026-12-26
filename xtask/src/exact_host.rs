//! Exact bun host for product Apple/Android builds (no Wawona.xcodeproj).

use crate::backend;
use crate::deps;
use crate::util::{cmd, env_or, root, run};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::fs;
use std::fs::OpenOptions;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

/// Serialize `stage_exact_app_with_link` + Exact bun so parallel `cargo xtask tip` runs do
/// not rename away `target/` while rustc is still writing.
struct ExactStageLock(std::fs::File);

impl ExactStageLock {
    fn acquire() -> Result<Self> {
        let lock_path = root().join(".build/exact-wawona-app.stage.lock");
        if let Some(p) = lock_path.parent() {
            fs::create_dir_all(p)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .with_context(|| format!("open {}", lock_path.display()))?;
        let fd = file.as_raw_fd();
        loop {
            let rc = unsafe { libc::flock(fd, libc::LOCK_EX) };
            if rc == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            bail!("flock LOCK_EX failed for {}: {err}", lock_path.display());
        }
        Ok(Self(file))
    }
}

impl Drop for ExactStageLock {
    fn drop(&mut self) {
        let fd = self.0.as_raw_fd();
        unsafe {
            libc::flock(fd, libc::LOCK_UN);
        }
    }
}

/// Sibling Exact checkout (…/Wawona/exact) or EXACT_ROOT.
pub fn exact_root() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("EXACT_ROOT") {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Ok(p);
        }
        bail!("EXACT_ROOT={} is not a directory", p.display());
    }
    let in_repo = root().join("exact");
    if in_repo.is_dir() {
        return Ok(in_repo);
    }
    let sibling = root().parent().unwrap().join("exact");
    if sibling.is_dir() {
        return Ok(sibling);
    }
    bail!("Exact checkout not found at {} or {} (set EXACT_ROOT)", in_repo.display(), sibling.display());
}

pub fn app_dir(exact: &Path) -> PathBuf {
    exact.join("apps/wawona")
}

/// Map cargo xtask target → Exact bun flags + deps sdk + backend slice.
pub struct ExactTarget {
    pub name: &'static str,
    pub bun_args: &'static [&'static str],
    pub sdk: &'static str,
    #[allow(dead_code)]
    pub device: bool,
}

pub fn target(name: &str) -> Result<ExactTarget> {
    let t = |name, bun_args, sdk, device| ExactTarget { name, bun_args, sdk, device };
    Ok(match name {
        "macos" => t("macos", &[], "macosx", false),
        "ios" => t("ios", &["--ios"], "iphonesimulator", false),
        "ios-device" => t("ios-device", &["--device"], "iphoneos", true),
        "ipados" => t("ipados", &["--ios"], "iphonesimulator", false),
        "tvos" => t("tvos", &["--tvos"], "appletvsimulator", false),
        "visionos" => t("visionos", &["--visionos"], "xrsimulator", false),
        "watchos" => t("watchos", &["--watchos"], "watchsimulator", false),
        "ios-modeb" => t("ios-modeb", &["--device"], "iphoneos", true),
        other => bail!("unknown Exact target {other}"),
    })
}

/// Stage deps + backend and return WAWONA_LINK_ARGS for Exact swiftc.
pub fn prepare_link(sdk: &str) -> Result<String> {
    prepare_link_inner(sdk, false)
}

/// Link args only. Skips deps/backend rebuild when `libwawona` already exists
/// (Exact Contract UI iteration: `cargo xtask agent grade --rebuild`).
pub fn prepare_link_quick(sdk: &str) -> Result<String> {
    prepare_link_inner(sdk, true)
}

fn prepare_link_inner(sdk: &str, quick: bool) -> Result<String> {
    let lib = root().join(".build/backend").join(sdk).join("lib");
    let wawona_a = lib.join("libwawona.a");
    if !(quick && wawona_a.is_file()) {
        deps::get(deps::GetArgs {
            sdks: vec![sdk.into()],
            build: false,
            out: None,
        })?;
        backend::main(backend::Args {
            slice: sdk.into(),
            profile: None,
            out: None,
        })?;
    }
    let deps_lib = root().join(".deps").join(sdk).join("lib");
    // Present.swift resolves WWNCore* via dlsym. Prefer libwawona.dylib when
    // present (avoids force_load compiler_rt duplicates in the .a). `-u`
    // anchors keep the dylib load even with no static refs at link time.
    let wawona_dylib = lib.join("libwawona.dylib");
    let mut args = vec![
        format!("-L{}", lib.display()),
        "-lwawona".into(),
        "-Xlinker".into(),
        "-u".into(),
        "-Xlinker".into(),
        "_WWNCoreNew".into(),
        "-Xlinker".into(),
        "-u".into(),
        "-Xlinker".into(),
        "_WWNCoreStart".into(),
        "-Xlinker".into(),
        "-u".into(),
        "-Xlinker".into(),
        "_WWNCoreProcessEvents".into(),
        "-Xlinker".into(),
        "-u".into(),
        "-Xlinker".into(),
        "_WWNCoreSetOutputSize".into(),
        "-Xlinker".into(),
        "-u".into(),
        "-Xlinker".into(),
        "_WWNBridgePopPendingBuffer".into(),
        "-framework".into(),
        "Metal".into(),
        "-framework".into(),
        "QuartzCore".into(),
        "-framework".into(),
        "IOSurface".into(),
    ];
    if !wawona_dylib.is_file() && wawona_a.is_file() {
        // Static-only slice: pull just the WWNCore objects via -u (no force_load).
        args.insert(1, format!("-L{}", lib.display()));
    }
    if deps_lib.is_dir() {
        args.insert(0, format!("-L{}", deps_lib.display()));
    }
    Ok(args.join(" "))
}

/// Exact holds `target/.exact-app-use.lock` for the whole `build.mjs` run. Do not rename the
/// staged tree away while that lock exists or swiftc/rustc lose their Intermediates paths.
fn wait_for_exact_app_use_unlock(staged: &Path) -> Result<()> {
    let lock = staged.join("target/.exact-app-use.lock");
    if !lock.exists() {
        return Ok(());
    }
    if try_clear_stale_exact_app_use_lock(&lock)? {
        return Ok(());
    }
    for attempt in 0..600 {
        if !lock.exists() || try_clear_stale_exact_app_use_lock(&lock)? {
            return Ok(());
        }
        if attempt == 0 {
            eprintln!(
                "exact-host: waiting for prior Exact build to release {}",
                lock.display()
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    bail!(
        "Exact build still holds {}; stop the prior tip/build before restaging",
        lock.display()
    );
}

/// Returns true when the lock file is gone (removed as stale or absent).
fn try_clear_stale_exact_app_use_lock(lock: &Path) -> Result<bool> {
    if !lock.exists() {
        return Ok(true);
    }
    use std::fs::OpenOptions;
    use std::os::unix::io::AsRawFd;
    let file = match OpenOptions::new().read(true).write(true).open(lock) {
        Ok(f) => f,
        Err(_) => return Ok(false),
    };
    let fd = file.as_raw_fd();
    let held = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
    if held == 0 {
        unsafe {
            libc::flock(fd, libc::LOCK_UN);
        }
        fs::remove_file(lock).ok();
        eprintln!("exact-host: removed stale {}", lock.display());
        return Ok(true);
    }
    Ok(false)
}

/// Xcode may still write under `target/.../Intermediates.noindex` while we restage; `rm -rf`
/// can then fail with "Directory not empty". Rename aside; delete prior `.trash.*` trees on
/// the next call so we never `remove_dir_all` a tree rustc may still be writing.
fn clear_staged_exact_app_tree(staged: &Path) -> Result<()> {
    wait_for_exact_app_use_unlock(staged)?;
    if let Some(parent) = staged.parent() {
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("exact-wawona-app.trash.") {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
    }
    if !staged.exists() {
        return Ok(());
    }
    let trash = staged.with_file_name(format!(
        "{}.trash.{}",
        staged
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("exact-wawona-app"),
        std::process::id()
    ));
    if fs::rename(staged, &trash).is_ok() {
        return Ok(());
    }
    for attempt in 0..8 {
        if fs::remove_dir_all(staged).is_ok() || !staged.exists() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(150 * (attempt + 1)));
    }
    bail!(
        "could not clear staged Exact app at {} (retry after stopping xcodebuild)",
        staged.display()
    );
}

/// Exact reads `host.<os>.link` in `app.json`; `WAWONA_LINK_ARGS` alone is ignored.
fn stage_exact_app_with_link(
    exact: &Path,
    t: &ExactTarget,
    link_args: &str,
) -> Result<PathBuf> {
    let src = app_dir(exact);
    let staged = root().join(".build/exact-wawona-app");
    clear_staged_exact_app_tree(&staged)?;
    // Never copy `apps/wawona/target`: huge, rebuilt here, and incremental races
    // ditto/rsync (missing artifacts → partial stage, no app.json).
    fs::create_dir_all(&staged)?;
    run(
        cmd("rsync")
            .args([
                "-a",
                "--delete",
                "--exclude",
                "target",
                "--exclude",
                ".git",
            ])
            .arg(format!("{}/", src.display()))
            .arg(&staged),
    )?;
    fix_staged_exact_vendor_patches(&staged, exact)?;
    fix_staged_exact_member_cargo_paths(&staged)?;
    stage_exact_staging_modules(&staged, t)?;
    let tokens: Vec<String> = link_args.split_whitespace().map(String::from).collect();
    if tokens.is_empty() {
        bail!("prepare_link returned empty link tokens");
    }
    let host_key = if t.name == "macos" { "macos" } else { "ios" };
    patch_app_json_host_link(&staged.join("app.json"), host_key, &tokens)?;
    eprintln!(
        "exact-host: staged {} with host.{}.link ({} tokens)",
        staged.display(),
        host_key,
        tokens.len()
    );
    Ok(staged)
}

/// Staged app lives under `.build/exact-wawona-app`; rewrite vendor patch paths to the
/// real Exact checkout (relative `../../vendor` from `apps/wawona` is wrong there).
fn fix_staged_exact_vendor_patches(staged: &Path, _exact: &Path) -> Result<()> {
    let cargo_path = staged.join("Cargo.toml");
    if !cargo_path.is_file() {
        return Ok(());
    }
    let raw = fs::read_to_string(&cargo_path)?;
    if !raw.contains("../../vendor/") {
        return Ok(());
    }
    // `build.mjs` rejects `apps/wawona/../../vendor`; staged tree must use this shape.
    let patched = raw.replace("../../vendor/", "../../../exact/vendor/");
    fs::write(&cargo_path, patched)
        .with_context(|| format!("write {}", cargo_path.display()))?;
    Ok(())
}

fn fix_staged_exact_member_cargo_paths(staged: &Path) -> Result<()> {
    for member in ["apple", "data", "windows"] {
        let cargo_path = staged.join(member).join("Cargo.toml");
        if !cargo_path.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&cargo_path)?;
        if !raw.contains("path = \"../../../") {
            continue;
        }
        let patched = raw.replace("path = \"../../../", "path = \"../../../../exact/");
        fs::write(&cargo_path, patched)
            .with_context(|| format!("write {}", cargo_path.display()))?;
    }
    Ok(())
}

/// Extra Exact module Swift copied into staged `apps/wawona` before bun build
/// (compositor-host argv without editing the Exact checkout).
fn stage_exact_staging_modules(staged: &Path, t: &ExactTarget) -> Result<()> {
    if t.name != "macos" {
        return Ok(());
    }
    let staging = root().join("scripts/exact-staging/modules/apple");
    if !staging.is_dir() {
        return Ok(());
    }
    let dest = staged.join("modules/apple");
    fs::create_dir_all(&dest)?;
    for entry in fs::read_dir(&staging)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "swift") {
            let target = dest.join(entry.file_name());
            fs::copy(entry.path(), &target)
                .with_context(|| format!("stage {}", target.display()))?;
        }
    }
    for name in [
        "RootlessPresentRouter.swift",
        "RootlessMetalWindow.swift",
        "WWNRootlessPresentScheduler.swift",
    ] {
        let src = root().join("Sources/WawonaApple/Present").join(name);
        let target = dest.join(name);
        fs::copy(&src, &target).with_context(|| format!("stage {}", target.display()))?;
    }
    let lock_src = root()
        .join("Sources/WawonaApple/Lifecycle")
        .join("WawonaProcessLock.swift");
    let lock_dst = dest.join("WawonaProcessLock.swift");
    fs::copy(&lock_src, &lock_dst).with_context(|| format!("stage {}", lock_dst.display()))?;
    eprintln!("exact-host: staged Exact modules from {}", staging.display());
    Ok(())
}

fn patch_app_json_host_link(path: &Path, host_key: &str, tokens: &[String]) -> Result<()> {
    let raw = fs::read_to_string(path).with_context(|| path.display().to_string())?;
    let mut root: Value =
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    let host = root
        .get_mut("host")
        .and_then(Value::as_object_mut)
        .context("app.json: missing host")?;
    let plat = host
        .entry(host_key)
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let obj = plat
        .as_object_mut()
        .context("app.json: host platform must be an object")?;
    obj.insert("link".into(), Value::Array(tokens.iter().map(|s| Value::String(s.clone())).collect()));
    fs::write(path, serde_json::to_string_pretty(&root)? + "\n")
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn bun() -> &'static str {
    "bun"
}

/// How Exact swiftc links product Rust (`libwawona`).
pub enum ExactLink {
    /// Stage deps + rebuild backend, then `-lwawona`.
    Full,
    /// Reuse existing `libwawona.a` when present (agent grade loop).
    Quick,
    /// Contract + `modules/apple` only. No deps, no backend, no `-lwawona`.
    /// Present / Terminal resolve `WWNCore*` / `wwn_term_*` via dlsym fallbacks.
    UiOnly,
}

/// Build Exact apps/wawona for one target. Returns the .app path when known.
pub fn build_apple(t: &ExactTarget) -> Result<PathBuf> {
    build_apple_inner(t, ExactLink::Full, None)
}

/// Exact Contract rebuild without refreshing deps / backend archives.
pub fn build_apple_quick(t: &ExactTarget) -> Result<PathBuf> {
    build_apple_inner(t, ExactLink::Quick, None)
}

/// Exact Contract + native modules only. Never touches Rust backend.
pub fn build_apple_ui(t: &ExactTarget) -> Result<PathBuf> {
    build_apple_inner(t, ExactLink::UiOnly, None)
}

/// Same as `build_apple_ui`, plus Exact `--url` so the tip hot-reloads
/// Contract from the web dev server (no full re-link on each edit).
pub fn build_apple_ui_live(t: &ExactTarget, url: &str) -> Result<PathBuf> {
    build_apple_inner(t, ExactLink::UiOnly, Some(url))
}

fn build_apple_inner(t: &ExactTarget, link: ExactLink, live_url: Option<&str>) -> Result<PathBuf> {
    let exact = exact_root()?;
    let link_args = match link {
        ExactLink::Full => prepare_link(t.sdk)?,
        ExactLink::Quick => prepare_link_quick(t.sdk)?,
        ExactLink::UiOnly => String::new(),
    };
    let _stage_lock = if matches!(link, ExactLink::UiOnly) {
        None
    } else {
        Some(ExactStageLock::acquire()?)
    };
    let build_app_dir = if matches!(link, ExactLink::UiOnly) {
        app_dir(&exact)
    } else {
        stage_exact_app_with_link(&exact, t, &link_args)?
    };
    let build_mjs = exact.join("host/apple/build.mjs");
    let mut c = cmd(bun());
    c.current_dir(&exact)
        .arg(&build_mjs)
        .args(t.bun_args)
        .arg("wawona-apple")
        .arg("--no-install")
        .env("WAWONA_LINK_ARGS", &link_args)
        .env("EXACT_APP_DIR", &build_app_dir)
        .env(
            "EXACT_DYLIB_ROOTS",
            root().join(".deps").join(t.sdk).join("store").display().to_string(),
        );
    if let Some(url) = live_url {
        // Exact requires --bundle|--run with --url so the opening plan sticks.
        c.arg("--bundle").arg("--url").arg(url);
        eprintln!(
            "exact-host: UI-only live reload via {url} (edit app.contract; web server must be up)."
        );
    } else if matches!(link, ExactLink::UiOnly) {
        eprintln!(
            "exact-host: UI-only (no libwawona). Edit apps/wawona/app.contract + modules/apple."
        );
    }
    run(&mut c)?;
    let app = find_wawona_app(&exact, t.name)?;
    mirror_exact_tip_at(t.name, &app)
}

/// Public bundle id for Exact `apps/wawona` (agent grade, `cargo ui`, …).
pub const EXACT_WAWONA_BUNDLE_ID: &str = "com.aspauldingcode.wawona.exact";

/// Copy an Exact-built `.app` into `Wawona/.build/exact/<name>/Wawona.app`.
pub fn mirror_exact_tip_at(name: &str, app: &Path) -> Result<PathBuf> {
    if !app.is_dir() {
        bail!("mirror_exact_tip_at: not a directory: {}", app.display());
    }
    if name == "macos" {
        let id = read_bundle_identifier(app)?;
        if id != EXACT_WAWONA_BUNDLE_ID {
            bail!(
                "refuse mirror {} (CFBundleIdentifier {}); need {}",
                app.display(),
                id,
                EXACT_WAWONA_BUNDLE_ID,
            );
        }
    }
    let tip = std::env::var_os("WAWONA_EXACT_MIRROR_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root().join(".build/exact").join(name))
        .join("Wawona.app");
    if tip != app {
        let _ = std::fs::remove_dir_all(&tip);
        std::fs::create_dir_all(tip.parent().unwrap())?;
        run(cmd("ditto").arg(app).arg(&tip))?;
    }
    if name == "macos" {
        stage_macos_xkb(&tip)?;
    }
    Ok(tip)
}

/// Copy a complete xkeyboard-config tree into `Contents/Resources/xkb`.
///
/// Provenance is the historical `.deps/macosx` slice until Ports replaces it.
/// Directory existence is not acceptance: rules, symbols, keycodes, and types
/// must all be present, and `rules/evdev` must contain rule syntax.
fn stage_macos_xkb(app: &Path) -> Result<()> {
    let src = crate::backend::macosx_xkb_config_root(&root()).ok_or_else(|| {
        anyhow::anyhow!(
            "macOS XKB database missing or incomplete under .deps/macosx (migration debt: historical slice, not Ports)"
        )
    })?;
    let dest = app.join("Contents/Resources/xkb");
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    run(cmd("ditto").arg(&src).arg(&dest))?;
    for sub in ["rules", "symbols", "keycodes", "types"] {
        if !dest.join(sub).is_dir() {
            bail!("staged XKB database missing {sub} from {}", src.display());
        }
    }
    eprintln!(
        "staged XKB database {} -> {}",
        src.display(),
        dest.display()
    );
    Ok(())
}

/// Locate latest Exact `wawona.exact` tip under the Exact checkout and mirror it.
pub fn sync_exact_tip_mirror(name: &str) -> Result<PathBuf> {
    let exact = exact_root()?;
    let app = find_wawona_app(&exact, name)?;
    mirror_exact_tip_at(name, &app)
}

fn read_bundle_identifier(app: &Path) -> Result<String> {
    let plist = app.join("Contents/Info.plist");
    if !plist.is_file() {
        bail!("missing {}", plist.display());
    }
    let out = std::process::Command::new("plutil")
        .args(["-extract", "CFBundleIdentifier", "raw"])
        .arg(&plist)
        .output()
        .with_context(|| format!("plutil {}", plist.display()))?;
    if !out.status.success() {
        bail!(
            "plutil CFBundleIdentifier: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn find_wawona_app(exact: &Path, name: &str) -> Result<PathBuf> {
    if let Ok(p) = std::env::var("WAWONA_APP_PATH") {
        let p = PathBuf::from(p);
        if p.is_dir() {
            if name == "macos" {
                let id = read_bundle_identifier(&p)?;
                if id != EXACT_WAWONA_BUNDLE_ID {
                    bail!(
                        "WAWONA_APP_PATH bundle id is {id}, expected {EXACT_WAWONA_BUNDLE_ID}"
                    );
                }
            }
            return Ok(p);
        }
    }
    // Exact host-dev: target/clients/<hash>/<bundleId>/<platform>/…/Wawona.app
    // Agent + `apps/wawona/app.json` use com.aspauldingcode.wawona.exact.
    // Legacy product tip builds still land under com.aspauldingcode.Wawona;
    // never mirror those into `.build/exact` (agent refuses wrong bundle id).
    const EXACT_ID: &str = EXACT_WAWONA_BUNDLE_ID;
    const PRODUCT_ID: &str = "com.aspauldingcode.Wawona";
    let mut exact_tip: Option<(std::time::SystemTime, PathBuf)> = None;
    let mut other: Option<(std::time::SystemTime, PathBuf)> = None;
    let mut saw_product = false;
    // The linked product is staged under Wawona/.build/exact-wawona-app.
    // The Exact checkout's apps/wawona/target is the UI-only host and must
    // not win the tip copy.
    for clients in [
        root().join(".build/exact-wawona-app/target/clients"),
        exact.join("target/clients"),
        exact.join("apps/wawona/target/clients"),
    ] {
        if !clients.is_dir() {
            continue;
        }
        for e in walkdir::WalkDir::new(&clients).max_depth(12).into_iter().flatten() {
            if e.file_name() != "Wawona.app" || !e.file_type().is_dir() {
                continue;
            }
            let path = e.path().to_path_buf();
            let m = e.metadata().ok().and_then(|m| m.modified().ok());
            let Some(m) = m else { continue };
            let is_exact = path.components().any(|c| c.as_os_str() == EXACT_ID);
            let is_product = path.components().any(|c| c.as_os_str() == PRODUCT_ID);
            if is_product {
                saw_product = true;
                continue;
            }
            if is_exact && exact_tip.as_ref().map(|(t, _)| m > *t).unwrap_or(true) {
                exact_tip = Some((m, path.clone()));
            } else if !is_exact
                && other.as_ref().map(|(t, _)| m > *t).unwrap_or(true)
            {
                other = Some((m, path));
            }
        }
    }
    if let Some((_, p)) = exact_tip.or(other) {
        return Ok(p);
    }
    for cand in [
        exact.join("apps/wawona/.exact/Wawona.app"),
        exact.join("target/host-dev/Wawona.app"),
        root().join(".build/exact").join(name).join("Wawona.app"),
    ] {
        if !cand.is_dir() {
            continue;
        }
        if name == "macos" {
            if let Ok(id) = read_bundle_identifier(&cand) {
                if id == EXACT_ID {
                    return Ok(cand);
                }
                continue;
            }
        } else {
            return Ok(cand);
        }
    }
    if let Some(p) = walkdir::WalkDir::new(exact.join("apps/wawona"))
        .max_depth(8)
        .into_iter()
        .flatten()
        .filter(|e| e.file_name() == "Wawona.app" && e.file_type().is_dir())
        .filter(|e| {
            if name != "macos" {
                return true;
            }
            read_bundle_identifier(e.path())
                .map(|id| id == EXACT_ID)
                .unwrap_or(false)
        })
        .map(|e| e.into_path())
        .next()
    {
        return Ok(p);
    }
    if saw_product {
        bail!(
            "found legacy product bundle under {PRODUCT_ID} but Exact agent needs {EXACT_ID}; \
             run `cargo xtask ui macos` or set WAWONA_APP_PATH to the Exact tip"
        );
    }
    bail!("Exact build produced no Wawona.app; set WAWONA_APP_PATH")
}

/// Device IPA via Exact --archive.
pub fn archive_ios(out: &Path) -> Result<PathBuf> {
    let exact = exact_root()?;
    let link = prepare_link("iphoneos")?;
    let build_mjs = exact.join("host/apple/build.mjs");
    let mut c = cmd(bun());
    c.current_dir(&exact)
        .arg(&build_mjs)
        .args(["--device", "wawona-apple", "--archive"])
        .arg(out)
        .env("WAWONA_LINK_ARGS", &link)
        .env("EXACT_APP_DIR", app_dir(&exact));
    // Prefer signed when Fastlane/operator set identity+profile; else unsigned for re-sign.
    if std::env::var_os("EXACT_IDENTITY").is_none() || std::env::var_os("EXACT_PROFILE").is_none() {
        c.arg("--unsigned");
    }
    run(&mut c)?;
    if !out.is_file() {
        bail!("Exact archive did not write {}", out.display());
    }
    Ok(out.to_path_buf())
}

/// Exact host that is not an Apple `.app`: web, windows, linux, asteroidos.
pub fn build_host(name: &str) -> Result<PathBuf> {
    let exact = exact_root()?;
    let app = app_dir(&exact);
    match name {
        "web" => {
            run(cmd(bun())
                .current_dir(&exact)
                .args(["host/web/build.mjs", "wawona-web"])
                .env("EXACT_APP_DIR", &app))?;
            let dist = exact.join("target/web-dist");
            if dist.is_dir() {
                return Ok(dist);
            }
            bail!("web build finished without {}", dist.display());
        }
        "linux" => {
            run(cmd(bun())
                .current_dir(&exact)
                .args(["scripts/build-linux.mjs", "wawona"])
                .env("EXACT_APP_DIR", &app))?;
            let bin = exact.join("target/host-dev/wawona-linux");
            if bin.is_file() {
                return Ok(bin);
            }
            bail!("linux build finished without {}", bin.display());
        }
        "asteroidos" => {
            run(cmd(bun())
                .current_dir(&exact)
                .args(["scripts/build-asteroid.mjs", "wawona"])
                .env("EXACT_APP_DIR", &app))?;
            let bin = exact.join("target/host-dev/wawona-asteroid");
            if bin.is_file() {
                return Ok(bin);
            }
            bail!("asteroid build finished without {}", bin.display());
        }
        "windows" => {
            if cfg!(windows) {
                run(cmd(bun())
                    .current_dir(&exact)
                    .args(["host/windows/build.mjs", "wawona"])
                    .env("EXACT_APP_DIR", &app))?;
                let exe = exact.join("target/release/wawona-windows.exe");
                if exe.is_file() {
                    return Ok(exe);
                }
                bail!("windows build finished without {}", exe.display());
            }
            // MSVC package is the Windows machine's. Darwin still compiles the crate.
            run(cmd("cargo")
                .current_dir(&exact)
                .args(["check", "-p", "wawona-windows"]))?;
            Ok(app.join("windows"))
        }
        other => bail!("unknown Exact host {other}"),
    }
}

/// Stage the product-owned Contract separately from the pinned framework checkout.
/// Never admit stale JNI binaries copied from the original product tree.
fn build_android_exact3(exact: &Path, abi: crate::slices::AndroidAbi, prepared_core: Option<&Path>) -> Result<PathBuf> {
    use std::io::Read;
    let root = root();
    let pin: toml::Value = toml::from_str(&fs::read_to_string(root.join("exact3-integration.toml"))?)?;
    let shared = pin["framework"]["pinned_commit"].as_str().context("missing Exact 3 framework pin")?;
    let x86_pin: toml::Value;
    let expected = if abi == crate::slices::AndroidAbi::X86_64 {
        x86_pin = toml::from_str(&fs::read_to_string(root.join("docs/android-exact3/x86_64-framework-pin.toml"))?)?;
        if x86_pin["shared_base"].as_str() != Some(shared) {
            bail!("x86_64 framework candidate no longer based on current shared Exact pin; converge first");
        }
        x86_pin["pinned_commit"].as_str().context("missing x86_64 framework candidate pin")?
    } else { shared };
    let revision = cmd("git").args(["rev-parse", "HEAD"]).current_dir(exact).output()?;
    if !revision.status.success() || String::from_utf8_lossy(&revision.stdout).trim() != expected {
        bail!("Exact source checkout must match pinned revision {expected}");
    }
    let _lock = ExactStageLock::acquire()?;
    let proof = std::env::var("WAWONA_ANDROID_LOCAL_SHM_PROOF").as_deref() == Ok("1");
    let input_proof = std::env::var("WAWONA_ANDROID_LOCAL_SHM_INPUT_PROOF").as_deref() == Ok("1");
    if input_proof && !proof { bail!("Android input proof requires explicit local SHM proof"); }
    if proof && prepared_core.is_some() { bail!("local SHM proof requires a freshly linked native core"); }
    let core = if let Some(path) = prepared_core {
        path.to_owned()
    } else {
        deps::get(deps::GetArgs {
            sdks: vec![abi.slice_name().into()],
            build: true,
            out: None,
        })?;
        backend::main(backend::Args {
            slice: abi.slice_name().into(),
            profile: Some("release".into()),
            out: None,
        })?;
        root.join(".build/backend").join(abi.slice_name()).join("jniLibs").join(abi.apk_abi()).join("libwawona.so")
    };
    let core_bytes = fs::read(&core)?;
    abi.validate_shared(&core_bytes)?;

    let source = root.join("apps/wawona-exact3");
    let staged = root.join(format!(".build/exact3-{}-app", abi.slice_name()));
    if staged.exists() {
        fs::remove_dir_all(&staged)?;
    }
    for item in walkdir::WalkDir::new(&source).into_iter().filter_entry(|e| {
        !matches!(e.file_name().to_str(), Some(".git" | ".exact" | "target" | ".cargo" | "node_modules" | "jniLibs"))
    }) {
        let item = item?;
        let dest = staged.join(item.path().strip_prefix(&source)?);
        if item.file_type().is_dir() {
            fs::create_dir_all(&dest)?;
        } else if item.file_type().is_file() {
            fs::copy(item.path(), &dest)?;
        } else {
            bail!("unsupported product staging entry {}", item.path().display());
        }
    }
    // The product source originally lived under Exact's apps/wawona. Keep
    // its relative API seams but resolve them against the actual pinned checkout.
    for (dir, name, framework_path) in [
        ("data", "exact-data-seam", "data/seam"),
        ("logic", "exact-logic-abi", "logic/abi"),
    ] {
        let manifest = staged.join(dir).join("Cargo.toml");
        let mut doc: toml_edit::DocumentMut = fs::read_to_string(&manifest)?.parse()?;
        let path = exact.join(framework_path);
        let path = path.to_str().context("Exact framework path is not UTF-8")?;
        doc["dependencies"][name]["path"] = toml_edit::value(path);
        fs::write(manifest, doc.to_string())?;
    }
    crate::android_xkb::stage(&root, &staged.join("modules/wawona-present/android"))?;
    fs::write(staged.join("modules/wawona-present/android/AndroidShmProofConfig.kt"),
        format!("package exact.local.wawona_present\ninternal object AndroidShmProofConfig {{ const val enabled = {proof}; const val inputEnabled = {input_proof} }}\n"))?;
    let jni = staged.join("modules/wawona-present/android/jniLibs").join(abi.apk_abi());
    fs::create_dir_all(&jni)?;
    fs::copy(&core, jni.join("libwawona.so"))?;
    let apk = root.join(format!(".build/exact3-{}/wawona.apk", abi.slice_name()));
    fs::create_dir_all(apk.parent().unwrap())?;
    // No prior APK can satisfy this build.
    if apk.exists() { fs::remove_file(&apk)?; }
    let mut build = cmd("sh");
    build.current_dir(exact).arg("android/hybrid/build.sh")
        .arg(&staged).arg("--out").arg(&apk).args(["--profile", "release", "--core"])
        .env_remove("RUSTUP_TOOLCHAIN");
    // Legacy default ARM command path remains byte-for-byte compatible.
    if abi == crate::slices::AndroidAbi::X86_64 { build.args(["--abi", abi.apk_abi()]); }
    run(&mut build)?;
    let mut archive = zip::ZipArchive::new(fs::File::open(&apk)?)?;
    let lib_prefix = format!("lib/{}/", abi.apk_abi());
    // Never accept mixed-ABI libraries or stale relabeled native payload.
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().context("invalid APK member name")?;
        if name.starts_with("lib/") && name.ends_with(".so") {
            if !name.starts_with(&lib_prefix) {
                bail!("mixed Android ABI member {name}");
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            abi.validate_shared(&bytes)?;
        }
    }
    for name in ["libwawona.so", "libexact_android.so"] {
        let mut entry = archive.by_name(&format!("{lib_prefix}{name}"))?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        abi.validate_shared(&bytes)?;
        if name == "libwawona.so" && bytes != core_bytes {
            bail!("packaged Wawona core differs from its admitted input library");
        }
    }
    Ok(apk)
}

#[cfg(test)]
mod android_exact3_tests {
    use super::*;

    #[test]
    fn android_package_refuses_wrong_native_abi_or_non_shared_binaries() {
        use crate::slices::AndroidAbi::{Arm64, X86_64};
        let mut elf = vec![0; 64];
        elf[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1]);
        elf[16] = 3;
        elf[18] = 183;
        assert!(Arm64.validate_shared(&elf).is_ok());
        elf[18] = 62;
        assert!(Arm64.validate_shared(&elf).is_err());
        assert!(X86_64.validate_shared(&elf).is_ok());
        elf[18] = 183;
        assert!(X86_64.validate_shared(&elf).is_err());
        elf[16] = 1;
        assert!(Arm64.validate_shared(&elf).is_err());
        assert!(Arm64.validate_shared(b"!<arch>").is_err());
    }
}

// Explicit proof-only replay of the published 001 x86_64 core receipt.
// This is not a release build or a fresh native-core compilation.
const VERIFIED_X86_CORE_SOURCE: &str = "add926ef65294db28eb6ec0087864103bf89dbb1";
const VERIFIED_X86_CORE_SHA256: &str = "9c5d88d6d39caec13064df491fc633926e7af7066b4674cfc5b3a3e657aebb6b";

fn x86_core_replay_path(path: &str) -> bool {
    matches!(path,
        "apps/wawona-exact3/app.contract" |
        "xtask/src/main.rs" |
        "xtask/src/exact_host.rs" |
        ".github/workflows/android-exact3-x86_64.yml" |
        ".github/workflows/android-exact3-x86-emulator.yml" |
        ".github/workflows/android-exact3-x86-repackage.yml")
        || path.starts_with("docs/android-exact3/x86_64-evidence-")
        || path.starts_with("scripts/android-x86-proof/")
}

pub fn repackage_verified_android_x86_64(core: &Path) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let root = root();
    let exact = exact_root()?;
    let core = core.canonicalize()?;
    let bytes = fs::read(&core)?;
    crate::slices::AndroidAbi::X86_64.validate_shared(&bytes)?;
    if format!("{:x}", Sha256::digest(&bytes)) != VERIFIED_X86_CORE_SHA256 {
        bail!("core is not the immutable x86_64 evidence-001 artifact");
    }
    let status = cmd("git").args(["status", "--porcelain", "--untracked-files=all"]).current_dir(&root).output()?;
    if !status.status.success() || !status.stdout.is_empty() {
        bail!("verified core replay requires a clean product checkout");
    }
    let changed = cmd("git").args(["diff", "--name-only", "--no-renames", "-z", VERIFIED_X86_CORE_SOURCE, "HEAD"]).current_dir(&root).output()?;
    if !changed.status.success() { bail!("cannot compare actual verified core source"); }
    for path in std::str::from_utf8(&changed.stdout)?.split('\0').filter(|p| !p.is_empty()) {
        if !x86_core_replay_path(path) {
            bail!("core source closure changed at {path}; use canonical fresh backend build");
        }
    }
    println!("verified-core-reuse=proof-only; source={VERIFIED_X86_CORE_SOURCE}; sha256={VERIFIED_X86_CORE_SHA256}");
    build_android_exact3(&exact, crate::slices::AndroidAbi::X86_64, Some(&core))
}

#[cfg(test)]
mod x86_core_replay_tests {
    #[test]
    fn android_x86_core_replay_rejects_core_dependency_changes() {
        use super::x86_core_replay_path;
        for path in ["apps/wawona-exact3/app.contract", "docs/android-exact3/x86_64-evidence-004/status.txt", "xtask/src/exact_host.rs"] {
            assert!(x86_core_replay_path(path));
        }
        for path in ["Cargo.lock", "Cargo.toml", "src/lib.rs", "protocols/wayland.xml", "build.rs", "xtask/src/backend.rs", "xtask/src/deps/build.rs", "docs/android-exact3/x86_64-framework-pin.toml", "apps/wawona-exact3/modules/wawona-present/android/CoreLibrary.kt", "exact3-integration.toml"] {
            assert!(!x86_core_replay_path(path));
        }
    }
}

/// Explicit x86_64 emulator source build, never selected implicitly for devices.
pub fn build_android_x86_64() -> Result<PathBuf> {
    let exact = exact_root()?;
    if !exact.join("android/hybrid/build.sh").is_file() { bail!("x86_64 requires Exact 3 source hybrid builder"); }
    build_android_exact3(&exact, crate::slices::AndroidAbi::X86_64, None)
}

/// Exact Android APK or AAB. `wear` sets the watch feature and standalone meta-data.
pub fn build_android(aab: bool, wear: bool) -> Result<PathBuf> {
    let exact = exact_root()?;
    if exact.join("android/hybrid/build.sh").is_file() {
        if aab || wear {
            bail!("Exact 3 Android handset/tablet APK is the supported package path; AAB/Wear OS require their own verified recipes");
        }
        return build_android_exact3(&exact, crate::slices::AndroidAbi::Arm64, None);
    }
    deps::get(deps::GetArgs {
        sdks: vec!["android".into()],
        build: false,
        out: None,
    })?;
    backend::main(backend::Args {
        slice: "android".into(),
        profile: Some("release".into()),
        out: None,
    })?;
    let exact = exact_root()?;
    let mut args = vec!["scripts/agent-android.mjs", "build", "wawona"];
    if aab {
        args.push("--aab");
    } else {
        args.push("--apk");
    }
    if wear {
        args.push("--wear");
    }
    run(cmd(bun())
        .current_dir(&exact)
        .args(&args)
        .env("EXACT_APP_DIR", app_dir(&exact)))?;
    let base = exact.join("host/android/app/build/wawona/outputs");
    let (dir, ext) = if aab {
        (base.join("bundle/release"), "aab")
    } else {
        (base.join("apk/release"), "apk")
    };
    let mut found: Vec<_> = std::fs::read_dir(&dir)
        .with_context(|| format!("read {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    match found.len() {
        1 => Ok(found.remove(0)),
        n => bail!("{} holds {n} .{ext} files", dir.display()),
    }
}

pub fn _env_or_exact_sim() -> String {
    env_or("EXACT_SIM", "iPhone 17 Pro")
}
