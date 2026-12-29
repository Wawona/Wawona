//! `cargo xtask deps get <sdk> --build`: build a slice from pinned upstream
//! sources with the slice's own compiler. No meson, cmake or pkg-config on
//! the host: each recipe in `deps.sources.toml` names its C sources, defines
//! and generated headers, and this module drives clang and the archiver.
//!
//! Layout written to `.deps/<sdk>`:
//!
//! - `pkg/<name>/{include,lib,lib/pkgconfig}` per package, `.pc` files
//!   relative to `${pcfiledir}`;
//! - `slice.json` with `@SLICE@/pkg/...` paths (readers substitute the
//!   slice directory), so the tree packs and unpacks anywhere.

use crate::util::*;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const JOBS: usize = 4;

#[derive(Deserialize)]
struct Sources {
    #[serde(default)]
    slices: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pkg: BTreeMap<String, Recipe>,
    xkb_data: Option<DataRecipe>,
}

#[derive(Deserialize, serde::Serialize)]
struct DataRecipe {
    version: String,
    url: String,
    sha256: String,
}

#[derive(Deserialize, serde::Serialize)]
struct Recipe {
    version: String,
    url: String,
    sha256: String,
    lib: String,
    sources: Vec<String>,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    defines: Vec<String>,
    #[serde(default)]
    cflags: Vec<String>,
    #[serde(default)]
    headers: Vec<String>,
    #[serde(default)]
    header_subdir: Option<String>,
    #[serde(default)]
    config_h: Option<ConfigH>,
    #[serde(default)]
    configure: Vec<Configure>,
    /// Files copied onto the unpacked source before compile. Used for the
    /// bison output Apple's `/usr/bin/bison` 2.3 cannot produce.
    #[serde(default)]
    overlay: Option<String>,
    pc: Pc,
}

#[derive(Deserialize, serde::Serialize)]
struct ConfigH {
    path: String,
    lines: Vec<String>,
}

#[derive(Deserialize, serde::Serialize)]
struct Configure {
    input: String,
    output: String,
}

#[derive(Deserialize, serde::Serialize)]
struct Pc {
    name: String,
    description: String,
    libs: String,
    #[serde(default)]
    cflags: Option<String>,
    #[serde(default)]
    requires: Option<String>,
}

/// The compiler, archiver and flags for one slice.
struct Toolchain {
    cc: Vec<String>,
    ar: Vec<String>,
    sizeof_long: u32,
}

fn missing_recipes(want: &[String], has: impl Fn(&str) -> bool) -> Vec<String> {
    want.iter().filter(|name| !has(name)).cloned().collect()
}

fn sources() -> Result<Sources> {
    let p = root().join("deps.sources.toml");
    toml::from_str(&read(&p)?).with_context(|| format!("parse {}", p.display()))
}

fn toolchain(sdk: &str) -> Result<Toolchain> {
    let s = crate::slices::get(sdk)?;
    if let Some(a) = &s.apple {
        let sysroot = output(cmd("xcrun").args(["--sdk", a.sdk, "--show-sdk-path"]))?.trim().to_string();
        let clang = output(cmd("xcrun").args(["--sdk", a.sdk, "--find", "clang"]))?.trim().to_string();
        let libtool = output(cmd("xcrun").args(["--sdk", a.sdk, "--find", "libtool"]))?.trim().to_string();
        let target = format!("{}{}{}", a.clang, s.min_os, if a.simulator { "-simulator" } else { "" });
        return Ok(Toolchain {
            cc: vec![clang, "-target".into(), target, "-isysroot".into(), sysroot],
            ar: vec![libtool, "-static".into(), "-o".into()],
            sizeof_long: if sdk.starts_with("watch") && !a.simulator { 4 } else { 8 },
        });
    }
    if sdk == "android" {
        let bin = crate::backend::android_ndk(&root())?.join("toolchains/llvm/prebuilt/darwin-x86_64/bin");
        return Ok(Toolchain {
            cc: vec![bin.join("clang").display().to_string(), format!("--target={}{}", s.triple, s.min_os)],
            ar: vec![bin.join("llvm-ar").display().to_string(), "rcsD".into()],
            sizeof_long: 8,
        });
    }
    if sdk == "linux" {
        return Ok(Toolchain { cc: vec!["cc".into()], ar: vec!["ar".into(), "rcsD".into()], sizeof_long: 8 });
    }
    bail!("no compiler for slice {sdk}")
}

pub fn build(sdk: &str, dst: &Path) -> Result<()> {
    if sdk == "src" {
        bail!("the src slice holds patched crate sources; fetch it from deps.lock");
    }
    let all = sources()?;
    let want = all.slices.get(sdk).with_context(|| format!("deps.sources.toml has no [slices] entry for {sdk}"))?;
    let missing = missing_recipes(want, |name| all.pkg.contains_key(name));
    if !missing.is_empty() {
        bail!(
            "{sdk}: deps.sources.toml has no recipe yet for: {}. Refusing to compile the packages that already have recipes.",
            missing.join(" ")
        );
    }
    let tc = toolchain(sdk)?;
    let cache = root().join("target/deps-src");
    std::fs::create_dir_all(dst.join("pkg"))?;
    let mut built = Vec::new();
    for name in want {
        let r = all.pkg.get(name).expect("missing recipes are rejected before compile");
        build_pkg(sdk, name, r, &tc, &cache, &dst.join("pkg").join(name))?;
        built.push(name.as_str());
    }
    if sdk == "macosx" {
        stage_xkb_data(all.xkb_data.as_ref().context("macOS source slice missing pinned XKB data recipe")?, &cache, &dst.join("bundle/Resources/share/X11/xkb"))?;
    }
    write_slice_json(dst, &built)?;
    let _ = std::fs::remove_file(dst.join(".sha256"));
    eprintln!("{sdk}: {} ({})", dst.display(), built.join(" "));
    Ok(())
}

/// Content id of a slice: every recipe it lists plus the build module
/// version. The deps workflow skips a slice whose id matches deps.lock.
pub fn slice_id(sdk: &str) -> Result<String> {
    let all = sources()?;
    let want = all.slices.get(sdk).with_context(|| format!("deps.sources.toml has no [slices] entry for {sdk}"))?;
    let mut h = Sha256::new();
    h.update(concat!("deps-build-", env!("CARGO_PKG_VERSION")).as_bytes());
    for name in want {
        h.update(name.as_bytes());
        match all.pkg.get(name) {
            Some(r) => h.update(recipe_id(sdk, r)?.as_bytes()),
            None => h.update(b"missing"),
        }
    }
    if sdk == "macosx" {
        h.update(serde_json::to_vec(all.xkb_data.as_ref().context("macOS source slice missing pinned XKB data recipe")?)?);
    }
    Ok(format!("sha256-src-{}", super::hex(&h.finalize())))
}

fn recipe_id(sdk: &str, r: &Recipe) -> Result<String> {
    let mut h = Sha256::new();
    h.update(sdk.as_bytes());
    h.update(include_bytes!("build.rs"));
    h.update(serde_json::to_vec(r)?);
    // Overlays are part of the source inputs even when their directory name
    // is unchanged. Include contents and relative names in deterministic
    // order, so a changed generated header cannot reuse an old archive.
    if let Some(rel) = &r.overlay {
        let overlay = root().join(rel);
        for entry in walkdir::WalkDir::new(&overlay).sort_by_file_name() {
            let entry = entry?;
            if entry.file_type().is_file() {
                let relative = entry.path().strip_prefix(&overlay)?.to_string_lossy();
                let bytes = std::fs::read(entry.path())?;
                h.update((relative.len() as u64).to_le_bytes());
                h.update(relative.as_bytes());
                h.update((bytes.len() as u64).to_le_bytes());
                h.update(bytes);
            }
        }
    }
    Ok(super::hex(&h.finalize()))
}

fn build_pkg(sdk: &str, name: &str, r: &Recipe, tc: &Toolchain, cache: &Path, out: &Path) -> Result<()> {
    let id = recipe_id(sdk, r)?;
    let archive = out.join("lib").join(format!("lib{}.a", r.lib));
    let expected_archive = read(out.join(".archive-sha256")).ok();
    let actual_archive = super::sha256_file(&archive).ok();
    let inc = r.header_subdir.as_ref().map(|d| out.join("include").join(d)).unwrap_or_else(|| out.join("include"));
    let headers_present = r.headers.iter().all(|h| inc.join(Path::new(h).file_name().unwrap()).is_file());
    if read(out.join(".recipe")).ok().as_deref() == Some(id.as_str())
        && expected_archive.is_some() && expected_archive == actual_archive
        && headers_present && out.join("lib/pkgconfig").join(format!("{}.pc", r.pc.name)).is_file()
    {
        eprintln!("{sdk}/{name}: up to date");
        return Ok(());
    }
    let src = unpack(name, r, cache)?;
    if let Some(rel) = &r.overlay {
        copy_tree(&root().join(rel), &src)?;
    }
    let work = root().join("target/deps-build").join(sdk).join(name);
    let _ = std::fs::remove_dir_all(&work);
    let gen = work.join("gen");
    std::fs::create_dir_all(&gen)?;

    let vars = template_vars(r, tc);
    if let Some(c) = &r.config_h {
        write(gen.join(&c.path), format!("{}\n", subst(&c.lines.join("\n"), &vars)))?;
    }
    for c in &r.configure {
        write(src.join(&c.output), subst(&read(src.join(&c.input))?, &vars))?;
    }

    let mut flags: Vec<String> = vec!["-O2".into(), "-fPIC".into(), "-g0".into(), "-w".into()];
    flags.push(format!("-I{}", gen.display()));
    flags.push(format!("-I{}", src.display()));
    flags.extend(r.include.iter().map(|i| format!("-I{}", src.join(i).display())));
    flags.extend(r.defines.iter().map(|d| format!("-D{d}")));
    flags.extend(r.cflags.iter().cloned());

    eprintln!("{sdk}/{name} {}: compiling {} files", r.version, r.sources.len());
    let objs = compile_all(&tc.cc, &flags, &src, &r.sources, &work.join("obj"))?;

    let _ = std::fs::remove_dir_all(out);
    let lib = out.join("lib");
    std::fs::create_dir_all(lib.join("pkgconfig"))?;
    let archive = lib.join(format!("lib{}.a", r.lib));
    let mut ar = cmd(&tc.ar[0]);
    ar.args(&tc.ar[1..]).arg(&archive).args(&objs).env("ZERO_AR_DATE", "1");
    run(&mut ar)?;

    let inc = match &r.header_subdir {
        Some(d) => out.join("include").join(d),
        None => out.join("include"),
    };
    std::fs::create_dir_all(&inc)?;
    for h in &r.headers {
        let from = src.join(h);
        std::fs::copy(&from, inc.join(from.file_name().unwrap())).with_context(|| format!("{name}: header {h}"))?;
    }
    write(lib.join("pkgconfig").join(format!("{}.pc", r.pc.name)), pc_file(r))?;
    write(out.join(".archive-sha256"), super::sha256_file(&archive)?)?;
    write(out.join(".recipe"), &id)?;
    Ok(())
}

fn template_vars(r: &Recipe, tc: &Toolchain) -> Vec<(String, String)> {
    let mut parts = r.version.split('.').chain(std::iter::repeat("0"));
    let (maj, min, mic) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
    vec![
        ("VERSION".into(), r.version.clone()),
        ("VERSION_MAJOR".into(), maj.into()),
        ("VERSION_MINOR".into(), min.into()),
        ("VERSION_MICRO".into(), mic.into()),
        ("PIXMAN_VERSION_MAJOR".into(), maj.into()),
        ("PIXMAN_VERSION_MINOR".into(), min.into()),
        ("PIXMAN_VERSION_MICRO".into(), mic.into()),
        ("SIZEOF_LONG".into(), tc.sizeof_long.to_string()),
    ]
}

fn subst(s: &str, vars: &[(String, String)]) -> String {
    vars.iter().fold(s.to_string(), |acc, (k, v)| acc.replace(&format!("@{k}@"), v))
}

fn pc_file(r: &Recipe) -> String {
    let mut s = format!(
        "prefix=${{pcfiledir}}/../..\nincludedir=${{prefix}}/include\nlibdir=${{prefix}}/lib\n\n\
         Name: {}\nDescription: {}\nVersion: {}\nLibs: -L${{libdir}} {}\nCflags: {}\n",
        r.pc.name,
        r.pc.description,
        r.version,
        r.pc.libs,
        r.pc.cflags.as_deref().unwrap_or("-I${includedir}"),
    );
    if let Some(req) = &r.pc.requires {
        s += &format!("Requires: {req}\n");
    }
    s
}

/// Compiles every source on up to `JOBS` threads.
fn compile_all(cc: &[String], flags: &[String], src: &Path, files: &[String], obj: &Path) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(obj)?;
    let jobs: Vec<(PathBuf, PathBuf)> =
        files.iter().map(|f| (src.join(f), obj.join(format!("{}.o", f.replace('/', "_"))))).collect();
    let chunks: Vec<Vec<(PathBuf, PathBuf)>> =
        jobs.chunks(jobs.len().div_ceil(JOBS).max(1)).map(|c| c.to_vec()).collect();
    std::thread::scope(|scope| -> Result<()> {
        let handles: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                scope.spawn(move || -> Result<()> {
                    for (s, o) in chunk {
                        let mut c = cmd(&cc[0]);
                        c.args(&cc[1..]).args(flags).arg("-c").arg(s).arg("-o").arg(o);
                        run(&mut c).with_context(|| format!("compile {}", s.display()))?;
                    }
                    Ok(())
                })
            })
            .collect();
        for h in handles {
            h.join().map_err(|_| anyhow::anyhow!("compile thread panicked"))??;
        }
        Ok(())
    })?;
    Ok(jobs.into_iter().map(|(_, o)| o).collect())
}

/// Downloads (cached by sha256) and unpacks one source archive; returns its
/// top-level directory.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(from).into_iter().filter_map(|e| e.ok()) {
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest)?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

fn fetch_verified(name: &str, url: &str, sha: &str, cache: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(cache)?;
    let file = cache.join(url.rsplit('/').next().unwrap_or(name));
    if !file.exists() || super::sha256_file(&file)? != sha {
        eprintln!("{name}: downloading {}", url);
        let tmp = file.with_extension("part");
        let mut body = ureq::get(url).call().with_context(|| format!("GET {}", url))?.into_body();
        let mut f = std::fs::File::create(&tmp)?;
        std::io::copy(&mut body.as_reader(), &mut f)?;
        let got = super::sha256_file(&tmp)?;
        if got != sha {
            let _ = std::fs::remove_file(&tmp);
            bail!("{name}: sha256 {got} does not match deps.sources.toml {}", sha);
        }
        std::fs::rename(&tmp, &file)?;
    }
    Ok(file)
}

fn unpack(name: &str, r: &Recipe, cache: &Path) -> Result<PathBuf> {
    let file = fetch_verified(name, &r.url, &r.sha256, cache)?;
    let dir = cache.join(format!("{name}-{}-src", r.version));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    run(cmd("tar").arg("-xf").arg(&file).arg("-C").arg(&dir).arg("--strip-components=1"))?;
    Ok(dir)
}

/// Stage the generated XKB runtime data from a checksum-verified, data-only
/// archive. The package's maintainer scripts and control metadata are never run.
pub(crate) fn stage_test_xkb_data() -> Result<PathBuf> {
    let all = sources()?;
    let recipe = all.xkb_data.as_ref().context("missing pinned XKB data recipe")?;
    let dest = root().join(".deps/xkb-data");
    stage_xkb_data(recipe, &root().join("target/deps-src"), &dest)?;
    Ok(dest)
}

fn stage_xkb_data(recipe: &DataRecipe, cache: &Path, dest: &Path) -> Result<()> {
    let package = fetch_verified("xkb-data", &recipe.url, &recipe.sha256, cache)?;
    let work = root().join("target/deps-build").join(format!("xkb-data-{}", std::process::id()));
    if work.exists() {
        std::fs::remove_dir_all(&work)?;
    }
    std::fs::create_dir_all(&work)?;
    let archive = work.join("data.tar.xz");
    let data = std::process::Command::new("/usr/bin/ar")
        .args(["-p"])
        .arg(&package)
        .arg("data.tar.xz")
        .output()?;
    if !data.status.success() || data.stdout.is_empty() {
        bail!("XKB data archive extraction failed");
    }
    std::fs::write(&archive, data.stdout)?;
    run(cmd("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&work)
        .args(["./usr/share/X11/xkb", "./usr/share/doc/xkb-data/copyright"]))?;
    let tree = work.join("usr/share/X11/xkb");
    for part in [
        "rules/evdev",
        "symbols/us",
        "keycodes/evdev",
        "types/complete",
        "compat/complete",
    ] {
        if !tree.join(part).is_file() || std::fs::metadata(tree.join(part))?.len() == 0 {
            bail!("incomplete XKB data: {part}");
        }
    }
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    // The package contains three relative rules aliases. Preserve them; the
    // destination is a private slice, and the verified archive is immutable.
    run(cmd("cp").args(["-R", "-P"]).arg(&tree).arg(&dest))?;
    std::fs::copy(
        work.join("usr/share/doc/xkb-data/copyright"),
        dest.join("LICENSE.debian"),
    )?;
    write(dest.join(".source-sha256"), &recipe.sha256)?;
    std::fs::remove_dir_all(work)?;
    Ok(())
}

fn write_slice_json(dst: &Path, pkgs: &[&str]) -> Result<()> {
    let p = |n: &str, sub: &str| format!("@SLICE@/pkg/{n}/{sub}");
    let j = serde_json::json!({
        "include_dirs": pkgs.iter().map(|n| p(n, "include")).collect::<Vec<_>>(),
        "lib_dirs": pkgs.iter().map(|n| p(n, "lib")).collect::<Vec<_>>(),
        "pkgconfig_dirs": pkgs.iter().map(|n| p(n, "lib/pkgconfig")).collect::<Vec<_>>(),
        "env": {},
    });
    write(dst.join("slice.json"), format!("{}\n", serde_json::to_string_pretty(&j)?))
}

#[cfg(test)]
mod tests {
    use super::missing_recipes;

    #[test]
    fn missing_names_are_every_declared_package_without_a_recipe() {
        let want = ["zlib", "expat", "pixman", "libffi", "epoll-shim", "libwayland", "xkbcommon", "iland-userland"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let present = ["zlib", "expat", "pixman"];
        let gap = missing_recipes(&want, |name| present.contains(&name));
        assert_eq!(gap, ["libffi", "epoll-shim", "libwayland", "xkbcommon", "iland-userland"]);
    }

    #[test]
    fn committed_iphoneos_slice_names_only_packages_with_recipes() {
        let all = super::sources().expect("deps.sources.toml");
        for sdk in ["iphoneos", "iphonesimulator", "macosx"] {
            let want = all.slices.get(sdk).unwrap();
            let missing = missing_recipes(want, |name| all.pkg.contains_key(name));
            assert!(missing.is_empty(), "{sdk}: {missing:?}");
        }
    }
}
