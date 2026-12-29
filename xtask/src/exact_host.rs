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

/// The admitted Exact 3 path supports only a full immutable native product
/// build today. Never fall through to Exact 2 or silently turn a quick/live
/// request into an expensive, non-live full rebuild.
fn use_exact3_macos(
    target: &str, handoff: bool, ci: bool, link: &ExactLink, live_url: Option<&str>,
) -> Result<bool> {
    if target != "macos" || (!handoff && !ci) {
        return Ok(false);
    }
    if matches!(link, ExactLink::Full) && live_url.is_none() {
        return Ok(true);
    }
    if handoff || !matches!(link, ExactLink::UiOnly) {
        bail!("Exact 3 macOS quick/UI-only/live builds are not implemented; use the full immutable native build");
    }
    // An older checkout without a handoff keeps the legacy UI-only route.
    Ok(false)
}

#[cfg(test)]
mod exact3_mode_tests {
    use super::{use_exact3_macos, ExactLink};

    #[test]
    fn exact3_macos_only_admits_the_supported_full_mode() {
        assert!(use_exact3_macos("macos", true, false, &ExactLink::Full, None).unwrap());
        assert!(use_exact3_macos("macos", false, true, &ExactLink::Full, None).unwrap());
        for (mode, url) in [
            (ExactLink::Quick, None),
            (ExactLink::UiOnly, None),
            (ExactLink::UiOnly, Some("http://localhost:3000")),
        ] {
            assert!(use_exact3_macos("macos", true, false, &mode, url).is_err());
            assert!(!use_exact3_macos("macos", false, false, &mode, url).unwrap());
            assert!(!use_exact3_macos("ios", true, true, &mode, url).unwrap());
        }
    }
}

fn build_apple_inner(t: &ExactTarget, link: ExactLink, live_url: Option<&str>) -> Result<PathBuf> {
    let exact3 = use_exact3_macos(t.name, crate::exact_source::ExactSource::present(&root()),
        std::env::var("GITHUB_ACTIONS").ok().as_deref() == Some("true"), &link, live_url)?;
    let exact = exact_root()?;
    if exact3 {
        return build_exact3_macos(&exact);
    }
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

/// Build the committed product with the *pinned* Exact 3 native CLI, never
/// the historical Exact 2 `apps/wawona` bun build. Stage beneath Exact/apps
/// so the product data/logic Cargo paths (`../../../data/seam`, etc.) resolve
/// to the admitted framework. No tracked source is rewritten.
fn build_exact3_macos(exact: &Path) -> Result<PathBuf> {
    use crate::exact_source::ExactSource;
    use std::process::Stdio;
    let source = ExactSource::load(&root())?;
    source.check_framework(exact)?;
    let _lock = ExactStageLock::acquire()?;
    // Reconstruct/validate the source slice on every full build, including
    // local invocations. A previous laptop slice cannot confer qualification.
    // Package-level caching verifies both recipe identity and archive digest.
    deps::get(deps::GetArgs {
        sdks: vec!["src".into(), "macosx".into()], build: true, out: None,
    })?;
    crate::backend::macosx_xkb_config_root(&root()).context("macOS XKB runtime data is not provisioned by the pinned source slice")?;
    let lib = root().join(".build/backend/macosx/lib");
    // Cargo may reuse incremental objects, but the backend invocation must
    // succeed freshly before linking the native product.
    backend::main(backend::Args { slice: "macosx".into(), profile: None, out: None })?;
    let slice = root().join(".deps/macosx/slice.json");
    let raw = fs::read_to_string(&slice).context("build the macOS source slice first")?;
    let dirs = crate::native_link::lib_dirs(&raw).map_err(anyhow::Error::msg)?;
    if !lib.join("libwawona.a").is_file()
        || !dirs
            .iter()
            .any(|d| Path::new(d).join("libxkbcommon.a").is_file())
    {
        bail!("Exact 3 requires actual linked Wawona and XKB archives");
    }

    let staged = exact
        .join("apps")
        .join(format!(".wawona-ci-{}", std::process::id()));
    fs::create_dir(&staged).context("create isolated Exact 3 product stage")?;
    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let stage = Stage(staged);
    let mut archive = cmd("git")
        .current_dir(root())
        .args(["archive", "--format=tar", &source.product_tree])
        .stdout(Stdio::piped())
        .spawn()?;
    let result =
        tar::Archive::new(archive.stdout.take().context("archive stdout")?).unpack(&stage.0);
    let status = archive.wait()?;
    result?;
    if !status.success() {
        bail!("committed Exact product archive failed: {status}");
    }
    let manifest = stage.0.join("app.json");
    let raw = fs::read_to_string(&manifest)?;
    let product: Value = serde_json::from_str(&raw)?;
    let link = product
        .pointer("/host/macos/link")
        .and_then(Value::as_array)
        .context("missing product host.macos.link")?;
    let mut tokens = vec![format!("-L{}", lib.display())];
    tokens.extend(dirs.iter().map(|d| format!("-L{d}")));
    for token in link {
        let token = token.as_str().context("non-string macOS linker token")?;
        if token.starts_with("-L") {
            bail!("product contains a workstation library path: {token}");
        }
        tokens.push(token.to_owned());
    }
    if !tokens.iter().any(|t| t == "-lwawona") || !tokens.iter().any(|t| t == "-lxkbcommon") {
        bail!("product manifest must explicitly link Wawona and XKB");
    }
    patch_app_json_host_link(&manifest, "macos", &tokens)?;
    // Build the source CLI under its own rust-toolchain.toml, not Wawona's
    // inherited nightly. Do not point EXACT_TOOLCHAIN_ROOT at a source checkout
    // (that variable selects an installed host pack, not source build mode).
    let target_dir = exact.join("target");
    run(cmd("cargo")
        .current_dir(exact)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("EXACT_TOOLCHAIN_ROOT")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .args([
            "build",
            "--locked",
            "-p",
            "exact-cli",
            "--bin",
            "exact",
            "--target-dir",
        ])
        .arg(&target_dir))?;
    let cli = target_dir.join("debug/exact");
    let out = root().join(".build/exact3-wawona-macos-output");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    run(cmd(cli)
        .current_dir(&stage.0)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("EXACT_TOOLCHAIN_ROOT")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_TARGET_DIR")
        .args(["build", "macos", "--unsigned", "--out"])
        .arg(&out)
        .arg("--json"))?;
    let app = out.join("Wawona.app");
    if !app.join("Contents/MacOS/Wawona").is_file() {
        bail!("Exact 3 CLI did not emit the Wawona native executable");
    }
    source.check_framework(exact)?;
    let product_after = ExactSource::load(&root())?;
    if product_after.pin != source.pin
        || product_after.product_head != source.product_head
        || product_after.product_tree != source.product_tree
    {
        bail!("product source or pin changed during native build");
    }
    mirror_exact_tip_at("macos", &app)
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

/// Exact Android APK or AAB. `wear` sets the watch feature and standalone meta-data.
pub fn build_android(aab: bool, wear: bool) -> Result<PathBuf> {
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
