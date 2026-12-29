//! `cargo xtask deps`: the per-SDK C libraries and bundle trees under `.deps`.
//!
//! `cargo xtask deps get <sdk> --build` builds a slice from pinned upstream
//! source (`deps.sources.toml`, sha256 checked) with the platform clang;
//! `deps pack` makes it relocatable and `deps push` publishes it to GHCR as
//! an OCI artifact. `deps.lock` records each slice's digest, and
//! `cargo xtask deps get <sdk>` downloads, verifies and unpacks it.

mod build;
mod migrate;
mod migration_graph;
mod oci;
mod pack;

use crate::util::*;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const REGISTRY: &str = "ghcr.io";
pub const REPOSITORY: &str = "wawona/deps";

#[derive(Serialize, Deserialize, Default)]
pub struct Lock {
    #[serde(default)]
    pub slices: BTreeMap<String, Entry>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    /// Content id of the slice inputs (recipe + pinned sources), so CI
    /// publishes only a slice that changed. `sha256-local-*` is a laptop proof.
    pub nar: String,
    /// sha256 of the .tar.zst, which is also its OCI blob digest.
    pub sha256: String,
    pub size: u64,
}

impl Lock {
    pub fn path() -> PathBuf {
        root().join("deps.lock")
    }
    pub fn load() -> Result<Self> {
        let p = Self::path();
        if !p.exists() {
            return Ok(Self::default());
        }
        Ok(toml::from_str(&read(p)?)?)
    }
    pub fn save(&self) -> Result<()> {
        let head = "# Prebuilt dependency slices (ghcr.io/wawona/deps). The deps workflow\n\
                    # writes this file; `cargo xtask deps get <sdk>` reads it.\n\n";
        write(Self::path(), format!("{head}{}", toml::to_string(self)?))
    }
}

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Fetch slices (an Xcode PLATFORM_NAME, android, or src) into .deps.
    Get(GetArgs),
    /// Make a built slice relocatable and archive it (CI).
    Pack { sdk: String, from: PathBuf, out: PathBuf },
    /// Publish an archive to GHCR and record it in deps.lock (CI).
    Push {
        sdk: String,
        archive: PathBuf,
        #[arg(long)]
        nar: String,
    },
    /// Print the content id deps.lock records for a slice.
    Nar { sdk: String },
    /// Print the content id of a slice's recipes in deps.sources.toml.
    Id { sdk: String },
    /// Fold the entries of other deps.lock files into this one (CI: one
    /// matrix job publishes each slice).
    Merge { locks: Vec<PathBuf> },
    /// Verify / refresh the remote-only slim `iphoneos` Smithay substrate.
    ///
    /// Keep-set only: libwayland, xkbcommon, pixman, epoll-shim, libffi,
    /// expat, zlib, iland-userland. Never ssh / waypipe / ffmpeg / wasm.
    /// Prefers `deps.lock` + `WAWONA_DEPS_MIRROR`.
    SlimIphoneos,
    /// Mach-O inventory for `.deps/macosx` (INFRA-002). Does not mutate the slice.
    InventoryMacosx,
    /// Stage the immutable, architecture-independent XKB database for tests.
    XkbData,
    /// Ports libxkbcommon into `.deps/macosx-candidate-xkb` + overlay slice.json.
    CandidateXkb,
}

#[derive(clap::Args)]
pub struct GetArgs {
    pub sdks: Vec<String>,
    /// Build the slices from pinned source instead of downloading them.
    #[arg(long)]
    pub build: bool,
    /// With --build: write slices under this directory instead of .deps.
    #[arg(long, requires = "build")]
    pub out: Option<PathBuf>,
}

pub fn main(c: Cmd) -> Result<()> {
    match c {
        Cmd::Get(a) => get(a),
        Cmd::Pack { sdk, from, out } => pack::pack(&sdk, &from, &out),
        Cmd::Push { sdk, archive, nar } => push(&sdk, &archive, &nar),
        Cmd::Nar { sdk } => {
            println!("{}", Lock::load()?.slices.get(&sdk).map(|e| e.nar.as_str()).unwrap_or(""));
            Ok(())
        }
        Cmd::Id { sdk } => {
            println!("{}", build::slice_id(&sdk)?);
            Ok(())
        }
        Cmd::Merge { locks } => {
            let mut lock = Lock::load()?;
            let base = lock.slices.clone();
            for p in locks {
                let other: Lock = toml::from_str(&read(&p)?)?;
                for (k, v) in other.slices {
                    if base.get(&k).map(|e| &e.sha256) != Some(&v.sha256) {
                        lock.slices.insert(k, v);
                    }
                }
            }
            lock.save()
        }
        Cmd::SlimIphoneos => slim_iphoneos(),
        Cmd::InventoryMacosx => migrate::inventory_macosx(),
        Cmd::XkbData => { println!("{}", build::stage_test_xkb_data()?.display()); Ok(()) },
        Cmd::CandidateXkb => migrate::candidate_xkb(),
    }
}

/// Slices one SDK needs: the watch app embeds in the iPhone app, and every
/// build reads the shared source slice.
///
/// Remote-only slim `iphoneos` does **not** auto-pull `watchos` (that used
/// to force a fat companion). Opt in with `WAWONA_DEPS_WITH_WATCH=1`.
fn expand(sdks: &[String]) -> Vec<String> {
    let with_watch = matches!(std::env::var("WAWONA_DEPS_WITH_WATCH").as_deref(), Ok("1") | Ok("true") | Ok("yes"));
    let mut v = vec!["src".to_string()];
    for s in sdks {
        let s = crate::slices::deps_name(s).to_string();
        let watch = match s.as_str() {
            "iphoneos" if with_watch => Some("watchos"),
            "iphonesimulator" if with_watch => Some("watchsimulator"),
            _ => None,
        };
        for x in std::iter::once(s).chain(watch.map(str::to_string)) {
            if !v.contains(&x) {
                v.push(x);
            }
        }
    }
    v
}

/// Content ids are `sha256-<base64>`. A `sha256-local-` prefix is a
/// proof written by `deps push` into `WAWONA_DEPS_MIRROR`, not a GHCR tag.
pub fn on_ghcr(nar: &str) -> bool {
    !nar.starts_with("sha256-local")
}

/// Slices whose lock location is a laptop proof. CI cannot fetch these.
/// Production fetch uses `on_ghcr` per slice. This list is the test oracle.
#[cfg(test)]
pub fn local_only_slices(lock: &Lock) -> Vec<String> {
    lock.slices.iter().filter(|(_, e)| e.nar.starts_with("sha256-local")).map(|(k, _)| k.clone()).collect()
}

pub fn get(a: GetArgs) -> Result<()> {
    if a.sdks.is_empty() {
        bail!("usage: cargo xtask deps get <sdk>... (macosx iphonesimulator iphoneos appletvsimulator xrsimulator android ...)");
    }
    let root = root();
    let dir = a.out.clone().unwrap_or_else(|| root.join(".deps"));
    std::fs::create_dir_all(&dir)?;
    let lock = Lock::load()?;
    for sdk in expand(&a.sdks) {
        let dst = dir.join(&sdk);
        if a.build && sdk == "src" && !a.sdks.iter().any(|s| s == "src") {
            continue;
        }
        if a.build && sdk != "src" {
            build::build(&sdk, &dst)?;
            // The default output is a live local slice. Keep explicit --out
            // staging relocatable for deps pack, but prepare the default
            // macOS slice for the strict Cargo runner immediately.
            if sdk == "macosx" && a.out.is_none() {
                expand_slice_placeholders(&dst)?;
            }
            continue;
        }
        let Some(e) = lock.slices.get(&sdk) else {
            if dst.exists() {
                eprintln!("{sdk}: not in deps.lock; using the local {}", dst.display());
                continue;
            }
            bail!("deps.lock has no {sdk} slice yet. Build it: cargo xtask deps get {sdk} --build");
        };
        if read(dst.join(".sha256")).ok().as_deref() == Some(e.sha256.as_str()) {
            if sdk == "macosx" {
                expand_slice_placeholders(&dst)?;
            }
            eprintln!("{sdk}: up to date");
            continue;
        }
        // `sha256-local-*` is a laptop proof. The blob is not on GHCR.
        // Anonymous token then returns HTTP 403 for every target.
        if !on_ghcr(&e.nar) {
            if oci::mirrored(&e.sha256) {
                fetch(&sdk, e, &dst)?;
            } else if dst.exists() {
                eprintln!("{sdk}: local deps.lock; using {}", dst.display());
            } else {
                bail!(
                    "{sdk}: deps.lock id {} is a local proof, not a GHCR blob. \
                     Set WAWONA_DEPS_MIRROR, or build it: cargo xtask deps get {sdk} --build",
                    e.nar
                );
            }
            continue;
        }
        fetch(&sdk, e, &dst)?;
    }
    if let Ok(team) = std::env::var("TEAM_ID") {
        if !team.is_empty() {
            write(dir.join("signing.xcconfig"), format!("DEVELOPMENT_TEAM = {team}\n"))?;
        }
    }
    for (link, target) in [("terminal", "src/terminal"), ("toolbar-keys", "src/toolbar-keys")] {
        symlink(target, dir.join(link))?;
    }
    link_path_crates(false)
}

/// Former path links for `waypipe/` / `coreutils/`. Both retired from the
/// product Cargo graph. Kept as a no-op so callers (`deps get src`, backend)
/// stay stable.
pub fn link_path_crates(_android: bool) -> Result<()> {
    Ok(())
}

fn remove(p: &Path) -> Result<()> {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p)?,
        Ok(_) => std::fs::remove_file(p)?,
        Err(_) => {}
    }
    Ok(())
}

fn fetch(sdk: &str, e: &Entry, dst: &Path) -> Result<()> {
    eprintln!("{sdk}: downloading {} MB", e.size / 1_000_000);
    let reader = oci::blob(&e.sha256)?;
    let mut hasher = Sha256::new();
    let tee = Tee { inner: reader, hasher: &mut hasher };
    let tmp = dst.with_extension("partial");
    remove(&tmp)?;
    std::fs::create_dir_all(&tmp)?;
    let mut ar = tar::Archive::new(zstd::Decoder::new(tee)?);
    ar.set_preserve_permissions(true);
    ar.unpack(&tmp).with_context(|| format!("unpack {sdk}"))?;
    // tar stops at its end blocks; hash the stream to its end.
    let mut rest = ar.into_inner().finish();
    std::io::copy(&mut rest, &mut std::io::sink())?;
    drop(rest);
    let got = hex(&hasher.finalize());
    if got != e.sha256 {
        remove(&tmp)?;
        bail!("{sdk}: sha256 {got} does not match deps.lock {}", e.sha256);
    }
    write(tmp.join(".sha256"), &e.sha256)?;
    remove(dst)?;
    std::fs::rename(&tmp, dst)?;
    // Readers that do not expand @SLICE@ (Gradle before the CMake replace,
    // older Studio caches) still need absolute paths on disk. Expand after
    // rename so the placeholder becomes the final .deps/<sdk> path.
    expand_slice_placeholders(dst)?;
    eprintln!("{sdk}: {}", dst.display());
    Ok(())
}

fn expand_slice_placeholders(dir: &Path) -> Result<()> {
    let abs = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()).to_string_lossy().into_owned();
    for name in ["wawona.properties", "slice.json"] {
        let p = dir.join(name);
        if !p.is_file() {
            continue;
        }
        let s = read(&p)?;
        if s.contains("@SLICE@") {
            write(&p, s.replace("@SLICE@", &abs))?;
        }
    }
    write_dyld_library_path_sidecar(dir)?;
    Ok(())
}

/// macOS cargo test runner sidecar. Same `native_link` interpretation as `build.rs`.
pub fn write_dyld_library_path_sidecar(dir: &Path) -> Result<()> {
    let json = dir.join("slice.json");
    if !json.is_file() {
        return Ok(());
    }
    let raw = read(&json)?;
    let path = crate::native_link::dyld_library_path(&raw).map_err(|e| anyhow::anyhow!(e))?;
    write(dir.join("dyld_library_path"), format!("{path}\n"))?;
    Ok(())
}

struct Tee<'a, R> {
    inner: R,
    hasher: &'a mut Sha256,
}

impl<R: Read> Read for Tee<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex(&h.finalize()))
}

/// Remote-only slim device substrate gate.
///
/// Ensures `.deps/iphoneos` is present (from `deps.lock` mirror or an
/// existing tree), refuses fat package names, and checks Mach-O platform
/// is iOS device (2), never iOS simulator (7).
fn slim_iphoneos() -> Result<()> {
    let root = root();
    let dst = root.join(".deps/iphoneos");
    let lock = Lock::load()?;
    if let Some(e) = lock.slices.get("iphoneos") {
        if read(dst.join(".sha256")).ok().as_deref() != Some(e.sha256.as_str()) {
            if oci::mirrored(&e.sha256) {
                fetch("iphoneos", e, &dst)?;
            } else if !dst.join("slice.json").is_file() {
                bail!(
                    "slim iphoneos missing. deps.lock wants {} but WAWONA_DEPS_MIRROR \
                     has no blob and .deps/iphoneos is empty. Never build the fat iphoneos.",
                    e.nar
                );
            } else {
                eprintln!("iphoneos: using existing {}", dst.display());
            }
        } else {
            eprintln!("iphoneos: up to date ({})", e.nar);
        }
    } else if !dst.join("slice.json").is_file() {
        bail!(
            "no [slices.iphoneos] in deps.lock and no .deps/iphoneos/slice.json. \
             Assemble slim device libs (wayland/xkb/pixman/epoll/ffi/iland), pack to \
             WAWONA_DEPS_MIRROR, record sha256-local-* in deps.lock. Never fat GHCR."
        );
    }

    assert_slim_iphoneos(&dst)?;
    eprintln!("iphoneos slim OK: {}", dst.display());
    Ok(())
}

fn assert_slim_iphoneos(dst: &Path) -> Result<()> {
    let raw = read(dst.join("slice.json"))?;
    let fat = [
        "ssh2",
        "libssh",
        "ffmpeg",
        "waypipe",
        "openssl",
        "fastfetch",
        "wawona-wasm",
        "wawona_relay",
        "wwn-ssh",
        "mbedtls",
    ];
    for needle in fat {
        if raw.contains(needle) {
            bail!(
                "{} still names fat package `{needle}`. Remote-only slim keep-set is \
                 wayland/xkbcommon/pixman/epoll-shim/ffi/expat/zlib/iland only.",
                dst.join("slice.json").display()
            );
        }
    }
    // Spot-check one .a is device platform 2 (LC_BUILD_VERSION).
    let store = ["pkg", "store"].iter().map(|d| dst.join(d)).find(|d| d.is_dir());
    let Some(store) = store else {
        bail!("{} has no pkg/ (run `cargo xtask deps get iphoneos --build`)", dst.display());
    };
    let mut saw = false;
    for e in walkdir::WalkDir::new(&store).into_iter().filter_map(|e| e.ok()) {
        if e.path().extension().and_then(|s| s.to_str()) != Some("a") {
            continue;
        }
        let out = std::process::Command::new("otool")
            .args(["-l"])
            .arg(e.path())
            .output()
            .with_context(|| format!("otool {}", e.path().display()))?;
        let text = String::from_utf8_lossy(&out.stdout);
        // platform 7 = iOS simulator; 2 = iOS device.
        if let Some(line) = text.lines().skip_while(|l| !l.contains("LC_BUILD_VERSION")).nth(2) {
            let p = line.split_whitespace().nth(1).unwrap_or("");
            if p == "7" {
                bail!("{} is iOS-simulator (platform 7). Device IPA needs platform 2.", e.path().display());
            }
            if p == "2" {
                saw = true;
                break;
            }
        }
    }
    if !saw {
        bail!("no device (platform 2) .a found under {}", store.display());
    }
    Ok(())
}

fn push(sdk: &str, archive: &Path, nar: &str) -> Result<()> {
    let sha = sha256_file(archive)?;
    let size = std::fs::metadata(archive)?.len();
    oci::push(sdk, archive, &sha, size)?;
    let mut lock = Lock::load()?;
    lock.slices.insert(sdk.to_string(), Entry { nar: nar.to_string(), sha256: sha, size });
    lock.save()
}

#[cfg(test)]
mod tests {
    use super::{local_only_slices, on_ghcr, Entry, Lock};
    use std::collections::BTreeMap;

    #[test]
    fn source_macos_placeholder_metadata_and_sidecar() {
        let dir = std::env::temp_dir().join(format!(
            "wawona-bootstrap-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let raw = r#"{"lib_dirs":["@SLICE@/pkg/xkbcommon/lib","@SLICE@/pkg/pixman/lib"]}"#;
        super::write(dir.join("slice.json"), raw).unwrap();
        super::write(dir.join("dyld_library_path"), "stale\n").unwrap();
        super::expand_slice_placeholders(&dir).unwrap();
        let abs = dir.canonicalize().unwrap();
        let text = super::read(dir.join("slice.json")).unwrap();
        assert!(!text.contains("@SLICE@"));
        assert_eq!(
            super::read(dir.join("dyld_library_path"))
                .unwrap()
                .trim_end(),
            format!("{0}/pkg/xkbcommon/lib:{0}/pkg/pixman/lib", abs.display())
        );
        super::expand_slice_placeholders(&dir).unwrap();
        assert_eq!(super::read(dir.join("slice.json")).unwrap(), text);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn local_proof_nars_stay_off_ghcr() {
        assert!(!on_ghcr("sha256-local-b36ec1858de0669a"));
        assert!(!on_ghcr("sha256-local-android"));
        assert!(on_ghcr("sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="));
    }

    #[test]
    fn src_local_proof_is_not_a_remote_location() {
        let mut slices = BTreeMap::new();
        slices.insert(
            "src".into(),
            Entry {
                nar: "sha256-local-b36ec1858de0669a".into(),
                sha256: "b36ec1858de0669a0c374d644d17e229a3141665bbec35670856866e13ed9282".into(),
                size: 2743628,
            },
        );
        slices.insert(
            "macosx".into(),
            Entry {
                nar: "sha256-local-17a8679cf16ec9cf".into(),
                sha256: "17a8679cf16ec9cfdf429d3ec914919db93c3755c732e32fea8b2def426e15cb".into(),
                size: 1,
            },
        );
        let local = local_only_slices(&Lock { slices });
        assert_eq!(local, ["macosx", "src"]);
        let mut published = BTreeMap::new();
        published.insert(
            "src".into(),
            Entry {
                nar: "sha256-b36ec1858de0669a".into(),
                sha256: "b36ec1858de0669a0c374d644d17e229a3141665bbec35670856866e13ed9282".into(),
                size: 2743628,
            },
        );
        assert!(local_only_slices(&Lock { slices: published }).is_empty());
    }
}
